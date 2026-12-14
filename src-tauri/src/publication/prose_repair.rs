//! Conservative repair of parser-approved sibling prose paragraphs.
//! Replacing a one-byte newline with a space preserves all UTF-8 source offsets.
use super::{
    model::{Block, ParagraphKind, Publication, Span, Style},
    write_file,
};
use crate::library::{Result, edition::Manifest};
use serde::Serialize;
use std::{collections::BTreeSet, path::Path};

#[derive(Default)]
pub(super) struct Candidates(BTreeSet<usize>);

impl Candidates {
    /// Parsers approve only direct, adjacent, ordinary paragraph siblings.
    pub fn observe(
        &mut self,
        model: &Publication,
        first: usize,
        previous: &mut bool,
        eligible: bool,
    ) {
        let current = eligible && model.blocks.len() == first + 1;
        if *previous
            && current
            && let Some(Block::Paragraph { start, .. }) = model.blocks.get(first)
        {
            self.0.insert(*start);
        }
        *previous = current;
    }

    pub fn finish(
        &self,
        model: &mut Publication,
        root: &Path,
        manifest: &mut Manifest,
    ) -> Result<()> {
        if manifest.publisher_version < 30 {
            return Ok(());
        }
        let repairs = self.repair(model, manifest.publisher_version >= 31)?;
        if !repairs.is_empty() {
            manifest.assets.push(write_file(
                root,
                "paragraph-repairs.json",
                &serde_json::to_vec(&repairs)?,
            )?);
            manifest.import_warnings.push(format!(
                "Rejoined {} likely split prose paragraphs.",
                repairs.len()
            ));
        }
        Ok(())
    }

    fn repair(&self, model: &mut Publication, allow_dialogue: bool) -> Result<Vec<Repair>> {
        let protected: BTreeSet<_> = model.structure.iter().map(|s| s.block).collect();
        let old = std::mem::take(&mut model.blocks);
        let mut mapping = vec![0; old.len() + 1];
        let mut blocks = Vec::with_capacity(old.len());
        let mut repairs = Vec::new();
        for (index, block) in old.into_iter().enumerate() {
            if index % 1024 == 0 {
                crate::import_cancel::check()?;
            }
            let repair = match (blocks.last(), &block) {
                (
                    Some(Block::Paragraph {
                        start: left_start,
                        end: left_end,
                        style: ParagraphKind::Body,
                        list: None,
                        ..
                    }),
                    Block::Paragraph {
                        start,
                        end,
                        style: ParagraphKind::Body,
                        list: None,
                        id: None,
                        ..
                    },
                ) if !protected.contains(&index)
                    && self.0.contains(start)
                    && model.text.get(*left_end..*start) == Some("\n")
                    && should_join(
                        &model.text[*left_start..*left_end],
                        &model.text[*start..*end],
                        allow_dialogue,
                    ) =>
                {
                    Some(Repair {
                        left_start: *left_start,
                        left_end: *left_end,
                        right_start: *start,
                        right_end: *end,
                    })
                }
                _ => None,
            };
            if let Some(repair) = repair {
                mapping[index] = blocks.len() - 1;
                if let (
                    Some(Block::Paragraph { end, spans, .. }),
                    Block::Paragraph {
                        end: right_end,
                        spans: right_spans,
                        ..
                    },
                ) = (blocks.last_mut(), block)
                {
                    spans.push(Span {
                        start: repair.left_end,
                        end: repair.right_start,
                        style: Style::default(),
                        link: None,
                    });
                    spans.extend(right_spans);
                    *end = right_end;
                }
                repairs.push(repair);
            } else {
                mapping[index] = blocks.len();
                blocks.push(block);
            }
        }
        *mapping.last_mut().unwrap() = blocks.len();
        for structure in &mut model.structure {
            structure.block = mapping[structure.block];
        }
        model.blocks = blocks;
        if !repairs.is_empty() {
            let mut text = std::mem::take(&mut model.text).into_bytes();
            for repair in &repairs {
                text[repair.left_end] = b' ';
            }
            model.text =
                String::from_utf8(text).expect("ASCII newline replacement preserves UTF-8");
        }
        Ok(repairs)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Repair {
    left_start: usize,
    left_end: usize,
    right_start: usize,
    right_end: usize,
}

fn first_letter(text: &str) -> Option<char> {
    text.trim_start_matches(|c: char| c.is_whitespace() || "\"'«„“‘([{〈《「『".contains(c))
        .chars()
        .next()
}
// Keep short dialogue turns and list items out. Only admit a marked turn
// with an earlier completed sentence and a new unfinished sentence in it.
fn dialogue_has_unfinished_sentence(text: &str) -> bool {
    let text = text.trim_start();
    let Some(tail) = text.strip_prefix(['-', '–', '—']) else {
        return false;
    };
    if !tail.starts_with(char::is_whitespace) || !first_letter(tail).is_some_and(char::is_uppercase)
    {
        return false;
    }
    let Some((before, after)) = tail.rsplit_once(['.', '!', '?']) else {
        return false;
    };
    before.ends_with(char::is_alphabetic)
        && after.starts_with(char::is_whitespace)
        && first_letter(after).is_some_and(char::is_uppercase)
        && after.split_whitespace().count() >= 3
}

fn should_join(left: &str, right: &str, allow_dialogue: bool) -> bool {
    (first_letter(left).is_some_and(char::is_alphabetic)
        || (allow_dialogue && dialogue_has_unfinished_sentence(left)))
        && first_letter(right).is_some_and(char::is_lowercase)
        && left
            .trim_end_matches(|c: char| c.is_whitespace() || "\"'»”’)]}〉》」』".contains(c))
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphabetic() || c == ',')
}

#[cfg(test)]
#[path = "prose_repair_tests.rs"]
mod tests;
