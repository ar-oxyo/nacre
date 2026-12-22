use crate::config::ThemeName;

pub type Rgba = [u8; 4];

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub body: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    /// Rails de progression, pastille de survol.
    pub faint: Rgba,
    /// Le seul accent, réservé aux niveaux et à la progression : trois teintes très proches.
    pub pearl: [Rgba; 3],
    pub warn: Rgba,
}

impl Theme {
    pub fn get(name: ThemeName) -> Self {
        match name {
            ThemeName::Nacre => Self {
                body: [5, 5, 6, 255],
                text: [240, 236, 229, 255],
                muted: [153, 148, 141, 255],
                faint: [255, 250, 240, 28],
                pearl: [[246, 226, 220, 255], [243, 240, 232, 255], [214, 228, 236, 255]],
                warn: [236, 160, 128, 255],
            },
            ThemeName::Encre => Self {
                body: [10, 10, 11, 255],
                text: [236, 236, 238, 255],
                muted: [146, 146, 152, 255],
                faint: [255, 255, 255, 28],
                pearl: [[236, 236, 238, 255]; 3],
                warn: [232, 158, 130, 255],
            },
            ThemeName::Craie => Self {
                body: [248, 246, 242, 255],
                text: [28, 27, 25, 255],
                muted: [108, 104, 97, 255],
                faint: [30, 25, 15, 28],
                pearl: [[52, 49, 45, 255]; 3],
                warn: [176, 74, 36, 255],
            },
        }
    }
}
