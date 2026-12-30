use std::path::Path;
use windows_sys::{Win32::System::Registry::*, core::w};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub bg: u32,
    pub ink: u32,
    pub accent: u32,
    pub track: u32,
    pub dark: bool,
}
fn system_dark() -> bool {
    let mut light = 1u32;
    let mut bytes = 4u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut light as *mut u32).cast(),
            &mut bytes,
        );
    }
    light == 0
}
fn color(text: &str) -> Option<u32> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.as_bytes().iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    Some(0xff000000 | u32::from_str_radix(hex, 16).ok()?)
}
impl Palette {
    pub fn load(home: &Path) -> Option<Self> {
        let text = match std::fs::read_to_string(home.join("config.toml")) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(_) => return None,
        };
        Some(Self::parse(&text, system_dark()))
    }

    // Only appearance fields reach the webview. Do not parse other config sections.
    pub fn parse(text: &str, system_dark: bool) -> Self {
        let mut dark = system_dark;
        let mut section = "";
        let mut light_colors = [0xffffffff, 0xff202020, 0xff0969da];
        let mut dark_colors = [0xff212121, 0xffececec, 0xff80bfff];
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                section = line
                    .split(']')
                    .next()
                    .unwrap_or("")
                    .trim_start_matches('[')
                    .trim();
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            let Some(quote @ ('"' | '\'')) = v.chars().next() else {
                continue;
            };
            let Some((value, _)) = v[1..].split_once(quote) else {
                continue;
            };
            let name = k.trim();
            if section == "desktop" && name == "appearanceTheme" {
                dark = match value {
                    "dark" => true,
                    "light" => false,
                    _ => system_dark,
                };
            } else {
                let colors = match section {
                    "desktop.appearanceDarkChromeTheme" => &mut dark_colors,
                    "desktop.appearanceLightChromeTheme" => &mut light_colors,
                    _ => continue,
                };
                let i = match name {
                    "surface" => 0,
                    "ink" => 1,
                    "accent" => 2,
                    _ => continue,
                };
                if let Some(c) = color(value) {
                    colors[i] = c;
                }
            }
        }
        let [bg, ink, accent] = if dark { dark_colors } else { light_colors };
        let mut track = 0xff000000;
        for shift in [0, 8, 16] {
            track |= ((((bg >> shift) & 255) * 4 + ((ink >> shift) & 255)) / 5) << shift;
        }
        Self {
            bg,
            ink,
            accent,
            track,
            dark,
        }
    }
    pub fn message(&self) -> String {
        format!(
            "theme:{},#{:06x},#{:06x},#{:06x}",
            if self.dark { "dark" } else { "light" },
            self.bg & 0xffffff,
            self.ink & 0xffffff,
            self.accent & 0xffffff
        )
    }
}

#[test]
fn reads_only_desktop_colors() {
    let config = "[desktop]\nappearanceTheme = 'light'\n[desktop.appearanceLightChromeTheme]\nsurface='#efefef' # ok\nink='#0a0b0c'\naccent='#1b2c3d'\n[ignored]\naccent='#112233'";
    assert_eq!(
        Palette::parse(config, true).message(),
        "theme:light,#efefef,#0a0b0c,#1b2c3d"
    );
    assert_eq!(
        Palette::parse("", true).message(),
        "theme:dark,#212121,#ececec,#80bfff"
    );
}
