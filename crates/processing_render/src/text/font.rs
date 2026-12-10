use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use parley::{FontContext, LayoutContext};

/// Font component: the resolved family name and the size `text_font` applies with it.
#[derive(Component)]
pub struct Font {
    pub family_name: String,
    pub size: Option<f32>,
}

/// Shared parley font and layout contexts.
#[derive(Resource, Clone)]
pub struct TextContext {
    inner: Arc<Mutex<TextContextInner>>,
}

struct TextContextInner {
    pub font_cx: FontContext,
    pub layout_cx: LayoutContext<Color>,
}

impl TextContext {
    pub fn new() -> Self {
        let mut font_cx = FontContext::default();

        // embedded NotoSans is the default font
        font_cx
            .collection
            .register_fonts(notosans::REGULAR_TTF.to_vec().into(), None);

        Self {
            inner: Arc::new(Mutex::new(TextContextInner {
                font_cx,
                layout_cx: LayoutContext::new(),
            })),
        }
    }

    /// Access both contexts at once; they're split so the closure can borrow
    /// each mutably.
    pub fn with<R>(&self, f: impl FnOnce(&mut FontContext, &mut LayoutContext<Color>) -> R) -> R {
        let mut inner = self.inner.lock().unwrap();
        let TextContextInner {
            ref mut font_cx,
            ref mut layout_cx,
        } = *inner;
        f(font_cx, layout_cx)
    }

    /// Register font bytes; returns the primary family name if one is found.
    pub fn load_font(&self, data: Vec<u8>) -> Option<String> {
        let mut inner = self.inner.lock().unwrap();
        let families = inner.font_cx.collection.register_fonts(data.into(), None);
        families.first().and_then(|(fam_id, _)| {
            inner
                .font_cx
                .collection
                .family_name(*fam_id)
                .map(|s| s.to_string())
        })
    }

    /// All available family names, system and registered.
    pub fn list_fonts(&self) -> Vec<String> {
        let mut inner = self.inner.lock().unwrap();
        inner
            .font_cx
            .collection
            .family_names()
            .map(|s| s.to_string())
            .collect()
    }

    /// Whether a family name is available.
    pub fn has_font(&self, name: &str) -> bool {
        let mut inner = self.inner.lock().unwrap();
        inner.font_cx.collection.family_id(name).is_some()
    }

    /// The installed family for a name, resolving generic names such as `sans-serif`.
    pub fn resolve_family(&self, name: &str) -> Option<String> {
        let mut inner = self.inner.lock().unwrap();
        let collection = &mut inner.font_cx.collection;
        if let Some(id) = collection.family_id(name) {
            return collection.family_name(id).map(str::to_string);
        }
        let generic = fontique::GenericFamily::parse(name)?;
        let id = collection.generic_families(generic).next()?;
        collection.family_name(id).map(str::to_string)
    }
}

impl Default for TextContext {
    fn default() -> Self {
        Self::new()
    }
}

/// Info about a variable font axis.
#[derive(Debug, Clone)]
pub struct FontAxisInfo {
    /// Four-character tag (e.g. "wght", "wdth").
    pub tag: String,
    /// Minimum axis value.
    pub min: f32,
    /// Maximum axis value.
    pub max: f32,
    /// Default axis value.
    pub default: f32,
}

/// Font metadata.
#[derive(Debug, Clone, Default)]
pub struct FontMetadata {
    pub family: String,
    pub style: String,
    pub weight: f32,
    pub width: f32,
    pub is_variable: bool,
}

impl TextContext {
    /// Variable font axes for a family.
    pub fn font_variations(&self, family: &str) -> Vec<FontAxisInfo> {
        let mut inner = self.inner.lock().unwrap();
        let family_info = match inner.font_cx.collection.family_by_name(family) {
            Some(f) => f,
            None => return Vec::new(),
        };
        let font_info = match family_info.default_font() {
            Some(f) => f,
            None => return Vec::new(),
        };

        font_info
            .axes()
            .iter()
            .map(|axis| {
                let tag_bytes = axis.tag.to_be_bytes();
                let tag = String::from_utf8_lossy(&tag_bytes).to_string();
                FontAxisInfo {
                    tag,
                    min: axis.min,
                    max: axis.max,
                    default: axis.default,
                }
            })
            .collect()
    }

    /// Metadata for a family.
    pub fn font_metadata(&self, family: &str) -> Option<FontMetadata> {
        use parley::FontStyle;

        let mut inner = self.inner.lock().unwrap();
        let family_info = inner.font_cx.collection.family_by_name(family)?;
        let font_info = family_info.default_font()?;

        let style = match font_info.style() {
            FontStyle::Normal => "normal".to_string(),
            FontStyle::Italic => "italic".to_string(),
            FontStyle::Oblique(_) => "oblique".to_string(),
        };

        Some(FontMetadata {
            family: family_info.name().to_string(),
            style,
            weight: font_info.weight().value(),
            width: font_info.width().ratio(),
            is_variable: !font_info.axes().is_empty(),
        })
    }
}

pub const DEFAULT_FONT_FAMILY: &str = "Noto Sans";

pub struct TextPlugin;

impl Plugin for TextPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(TextContext::new());
    }
}
