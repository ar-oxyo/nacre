//! Icônes au trait, dessinées pour Nacre sur une grille de 16 avec la même épaisseur.

use std::fmt::Write;

macro_rules! icons {
    ($($id:ident $name:literal $stroke:literal $fill:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Icon { $($id),* }

        impl Icon {
            #[cfg(test)]
            pub const ALL: &[Icon] = &[$(Icon::$id),*];

            /// Nom public, utilisé par les modules.
            pub fn by_name(name: &str) -> Option<Self> {
                match name { $($name => Some(Icon::$id),)* _ => None }
            }

            /// (tracé, remplissage)
            fn paths(self) -> (&'static str, &'static str) {
                match self { $(Icon::$id => ($stroke, $fill)),* }
            }
        }
    };
}

icons! {
    Play "play" "" "M5 3.2v9.6c0 .5.5.8.9.5l7.2-4.8c.4-.2.4-.8 0-1L5.900 2.700C5.500 2.400 5 2.700 5 3.200z";
    Pause "pause" "" "M4.500 3h2v10h-2zM9.500 3h2v10h-2z";
    Next "next" "M12.500 3.500v9" "M3.500 3.900v8.200c0 .5.5.7.9.5l6-4.100c.3-.2.3-.7 0-.9l-6-4.200c-.4-.3-.9 0-.9.5z";
    Previous "previous" "M3.500 3.500v9" "M12.500 3.900v8.200c0 .5-.5.7-.9.5l-6-4.100c-.3-.2-.3-.7 0-.9l6-4.200c.4-.3.9 0 .9.5z";
    Volume "volume" "M2.500 6.200v3.600h2.300L8 12.600V3.400L4.800 6.200zM10.500 6a2.900 2.900 0 0 1 0 4M12.500 4a5.700 5.700 0 0 1 0 8" "";
    Muted "muted" "M2.500 6.200v3.600h2.300L8 12.600V3.400L4.800 6.200zM10.800 6.300l3.400 3.400M14.200 6.300l-3.400 3.400" "";
    Sun "sun" "M8 5.200a2.800 2.800 0 1 0 0 5.600a2.800 2.800 0 1 0 0-5.600M8 1.500v1.200M8 13.300v1.200M1.500 8h1.200M13.300 8h1.200M3.400 3.400l.8.8M11.800 11.800l.8.8M3.400 12.600l.8-.8M11.800 4.200l.8-.8" "";
    Keyboard "keyboard" "M3 4.500h10a1.500 1.500 0 0 1 1.500 1.500v4a1.500 1.500 0 0 1-1.500 1.500H3A1.500 1.500 0 0 1 1.500 10V6A1.500 1.500 0 0 1 3 4.500zM5.500 9.300h5M4.500 6.900h.01M7 6.900h.01M9.300 6.900h.01M11.600 6.900h.01" "";
    Microphone "microphone" "M8 2a2 2 0 0 1 2 2v3.500a2 2 0 0 1-4 0V4a2 2 0 0 1 2-2zM3.800 7.500a4.200 4.200 0 0 0 8.400 0M8 11.700V14" "";
    Bolt "bolt" "M8.800 1.800L3.800 9h3.700l-.4 5.200L12.200 7H8.500z" "";
    Battery "battery" "M3 5h8.500A1.500 1.500 0 0 1 13 6.500v3a1.500 1.500 0 0 1-1.500 1.500H3a1.500 1.500 0 0 1-1.500-1.500v-3A1.500 1.500 0 0 1 3 5zM14.800 7.200v1.600" "M3.200 6.700h1.800v2.600H3.200z";
    Bell "bell" "M3.500 11.300c.9-.9 1.200-2 1.200-4.300a3.300 3.300 0 0 1 6.600 0c0 2.300.3 3.400 1.200 4.300zM6.800 13.500a1.300 1.300 0 0 0 2.400 0" "";
    Calendar "calendar" "M3.500 3.500h9A1 1 0 0 1 13.500 4.500v8a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1zM2.500 6.700h11M5.500 2v2.500M10.500 2v2.500" "";
    Course "course" "M8 4.200C6.800 3.300 5 3 2.500 3v9.300c2.500 0 4.300.3 5.500 1.200 1.200-.9 3-1.200 5.500-1.200V3C11 3 9.200 3.300 8 4.200zM8 4.200v9.300" "";
    Deadline "deadline" "M3.800 14V2.800M3.800 3.200c2.800-1.500 5 1.300 8.700 0v6c-3.700 1.300-5.900-1.500-8.700 0" "";
    Logtime "clock" "M8 2.200a5.800 5.800 0 1 0 0 11.600a5.800 5.800 0 1 0 0-11.600M8 4.900V8l2.100 1.400" "";
    Lyrics "lyrics" "M2.500 4h7M2.500 8h11M2.500 12h5.500" "";
    Check "check" "M3 8.500l3.300 3.300L13 4.800" "";
    Alert "alert" "M8 2.500l6 10.700H2zM8 6.500v3M8 11.400h.01" "";
    Mail "mail" "M3 3.800h10a1 1 0 0 1 1 1v6.400a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V4.800a1 1 0 0 1 1-1zM2.300 4.500L8 8.700l5.700-4.200" "";
    Code "code" "M5.300 4.500L2 8l3.300 3.500M10.700 4.500L14 8l-3.300 3.500" "";
    Download "download" "M8 2.500v7.300M4.900 6.900L8 10l3.100-3.100M3 13.300h10" "";
    Dot "dot" "" "M8 6a2 2 0 1 0 0 4a2 2 0 1 0 0-4";
    Note "note" "M6 12V3.700l7-1.400v8.200M6 12a1.900 1.700 0 1 1-3.800 0a1.900 1.700 0 1 1 3.800 0M13 10.500a1.900 1.700 0 1 1-3.800 0a1.900 1.700 0 1 1 3.800 0" "";
}

impl Icon {
    pub fn svg(self, [r, g, b, a]: [u8; 4]) -> String {
        let (stroke, fill) = self.paths();
        let color = format!("#{r:02x}{g:02x}{b:02x}");
        let opacity = f32::from(a) / 255.0;
        let mut s = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" opacity="{opacity}">"#);
        if !fill.is_empty() {
            let _ = write!(s, r#"<path d="{fill}" fill="{color}"/>"#);
        }
        if !stroke.is_empty() {
            let _ = write!(s, r#"<path d="{stroke}" fill="none" stroke="{color}" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#);
        }
        s + "</svg>"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_draws_something() {
        for icon in Icon::ALL {
            let tree = resvg::usvg::Tree::from_str(&icon.svg([255; 4]), &Default::default(), &Default::default()).unwrap();
            let mut p = tiny_skia::Pixmap::new(32, 32).unwrap();
            resvg::render(&tree, tiny_skia::Transform::from_scale(2.0, 2.0), &mut p.as_mut());
            let ink = p.pixels().iter().filter(|c| c.alpha() > 100).count();
            assert!(ink > 20, "{icon:?} : {ink}");
        }
    }
}
