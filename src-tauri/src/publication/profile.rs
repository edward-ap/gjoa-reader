//! Immutable publishing choices. Layout uses 19-unit em coordinates; display
//! maps them uniformly to the selected text size, without stretching glyphs.
use serde::{Deserialize, Serialize};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FormFactor {
    #[default]
    Computer,
    Tablet,
    Phone,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublishingProfile {
    pub form_factor: FormFactor,
    pub width: u32,
    pub height: u32,
    pub font_size: u32,
}
impl Default for PublishingProfile {
    fn default() -> Self {
        Self {
            form_factor: FormFactor::Computer,
            width: 800,
            height: 1120,
            font_size: 19,
        }
    }
}
impl PublishingProfile {
    pub fn validate(self) -> Result<(), String> {
        let preset = match self.form_factor {
            FormFactor::Computer => Some((800, 1120)),
            FormFactor::Tablet => Some((640, 896)),
            FormFactor::Phone => Some((360, 720)),
            FormFactor::Custom => None,
        };
        if !(320..=1600).contains(&self.width)
            || !(480..=2400).contains(&self.height)
            || !(14..=30).contains(&self.font_size)
            || preset.is_some_and(|size| size != (self.width, self.height))
        {
            return Err("Invalid publishing profile".into());
        }
        Ok(())
    }
    pub fn scale(self) -> f32 {
        self.font_size as f32 / 19.
    }
    pub fn layout_width(self) -> f32 {
        self.width as f32 / self.scale()
    }
    pub fn layout_height(self) -> f32 {
        self.height as f32 / self.scale()
    }
    pub fn fingerprint(self) -> String {
        crate::library::store::hash_id(&[
            "reader-publishing-profile-v1",
            &serde_json::to_string(&self).expect("profile serialization"),
        ])
    }
}

// The existing synchronous composers share geometry through this bounded scope,
// just like the cancellation/diagnostic scopes. No async work or global preference
// reads occur inside it. Nested calls and unwinding restore the previous snapshot.
thread_local! { static ACTIVE: Cell<PublishingProfile> = Cell::new(PublishingProfile::default()); }
pub(crate) fn current() -> PublishingProfile {
    ACTIVE.with(Cell::get)
}
pub(crate) fn with<T>(profile: PublishingProfile, operation: impl FnOnce() -> T) -> T {
    struct Restore(PublishingProfile);
    impl Drop for Restore {
        fn drop(&mut self) {
            ACTIVE.with(|active| active.set(self.0));
        }
    }
    let _restore = Restore(ACTIVE.with(|active| active.replace(profile)));
    operation()
}
pub(crate) fn width() -> u32 {
    current().layout_width().ceil() as u32
}
pub(crate) fn height() -> u32 {
    current().layout_height().ceil() as u32
}
pub(crate) fn page_left() -> f32 {
    current().layout_width() / 800. * 72.
}
pub(crate) fn page_right() -> f32 {
    current().layout_width() - page_left()
}
pub(crate) fn vertical(y: f32) -> f32 {
    current().layout_height() / 1120. * y
}
pub(crate) fn page_top() -> f32 {
    vertical(72.)
}
pub(crate) fn page_bottom() -> f32 {
    vertical(1032.)
}
pub(crate) fn page_capacity() -> f32 {
    page_bottom() - page_top()
}
pub(crate) fn centered_images() -> bool {
    current().form_factor == FormFactor::Phone
}
