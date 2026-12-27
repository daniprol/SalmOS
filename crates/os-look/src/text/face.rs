//! The fonts that are built in, and a font at a size.

use serde::{Deserialize, Serialize};

macro_rules! faces {
    ($($name:ident = $file:literal),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Face { $($name),* }

        impl Face {
            pub(super) fn bytes(self) -> &'static [u8] {
                match self {
                    $(Face::$name => include_bytes!(concat!("../../fonts/", $file, ".ttf"))),*
                }
            }
        }
    };
}

faces! {
    Inter = "Inter-Regular", InterMedium = "Inter-Medium", InterSemi = "Inter-SemiBold",
    Instrument = "InstrumentSans-Regular", InstrumentMedium = "InstrumentSans-Medium",
    InstrumentSemi = "InstrumentSans-SemiBold", SplineMono = "SplineSansMono",
    Geist = "Geist-Regular", GeistMedium = "Geist-Medium", GeistSemi = "Geist-SemiBold", GeistMono = "GeistMono",
    Roboto = "Roboto-Regular", RobotoMedium = "Roboto-Medium", RobotoMono = "RobotoMono",
    Noto = "NotoSans-Regular", NotoSemi = "NotoSans-SemiBold",
    Space = "SpaceGrotesk-Medium", SpaceBold = "SpaceGrotesk-Bold", Archivo = "ArchivoBlack",
    Comic = "ComicNeue-Regular", ComicBold = "ComicNeue-Bold", Bangers = "Bangers",
    Vera = "DejaVuCondensed", VeraBold = "DejaVuCondensed-Bold", VeraMono = "DejaVuMono", Fira = "FiraSans-Bold",
    JetBrains = "JetBrainsMono", Pixel = "Salm95", PixelBold = "Salm95-Bold",
}
impl Face {
    pub fn is_pixel(self) -> bool {
        matches!(self, Face::Pixel | Face::PixelBold)
    }
    pub fn cap_height(self) -> f32 {
        match self {
            Face::Pixel | Face::PixelBold => 9. / 11.,
            Face::Bangers => 0.72,
            _ => 0.71,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Font {
    pub face: Face,
    pub size: f32,
    /// Extra space between letters.
    #[serde(default)]
    pub track: f32,
    /// Letters lean to the right, like in italics. No theme has a face for that.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub leans: bool,
}
pub const fn font(face: Face, size: f32) -> Font {
    Font { face, size, track: 0., leans: false }
}
impl Font {
    pub const fn track(mut self, t: f32) -> Font {
        self.track = t;
        self
    }
    pub const fn leaning(mut self) -> Font {
        self.leans = true;
        self
    }
    pub const fn size(mut self, s: f32) -> Font {
        self.size = s;
        self
    }
}
