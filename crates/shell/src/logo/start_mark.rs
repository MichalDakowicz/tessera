//! The pictures the Start button can show, bundled as PNGs and scaled on demand.

use tessera_core::StartIcon;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::UI::Shell::SHCreateMemStream;

use super::{scale, started, Logo};

/// The bundled PNG of `icon`. The Windows 11 logo is 96 px with its per-pane gradients;
/// the others are 256 px, a whole multiple of their 64 unit design grid.
/// Unknown icon names fall back to Hidden T.
fn png(icon: &StartIcon) -> &'static [u8] {
    match icon.resolved() {
        StartIcon::Windows => include_bytes!("../../assets/windows-11.png"),
        StartIcon::HiddenT | StartIcon::Other(_) => include_bytes!("../../assets/start-hidden-t.png"),
        StartIcon::Cube => include_bytes!("../../assets/start-cube.png"),
        StartIcon::Split => include_bytes!("../../assets/start-split.png"),
    }
}

/// Side of the Start picture at 96 dpi on a bar with `bar_icon` px icons. The Windows logo
/// fills its square, so it is drawn a little smaller than an app icon; the tessera designs
/// carry their own margin and take the whole icon box.
pub fn mark_size(icon: &StartIcon, bar_icon: i32) -> i32 {
    match icon.resolved() {
        StartIcon::Windows => bar_icon * 22 / 24,
        StartIcon::HiddenT | StartIcon::Cube | StartIcon::Split | StartIcon::Other(_) => bar_icon,
    }
}

/// `icon` scaled to `px`. `None` if GDI+ is unavailable.
///
/// # Safety
///
/// GDI+ must be started.
pub unsafe fn render(icon: &StartIcon, px: i32) -> Option<Logo> {
    if !started() {
        return None;
    }
    let stream = SHCreateMemStream(Some(png(icon)))?;
    let mut src: *mut GpBitmap = std::ptr::null_mut();
    if GdipCreateBitmapFromStream(&stream, &mut src) != Status(0) || src.is_null() {
        return None;
    }
    // GDI+ reads the stream lazily, so scale before the stream is released.
    scale(src, px)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [StartIcon; 4] = [StartIcon::Windows, StartIcon::HiddenT, StartIcon::Cube, StartIcon::Split];

    #[test]
    fn every_icon_bundles_a_png() {
        for icon in &ALL {
            assert!(png(icon).starts_with(b"\x89PNG"), "{icon:?}");
        }
    }

    #[test]
    fn windows_logo_is_drawn_smaller_than_the_tessera_designs() {
        assert_eq!(ALL.iter().map(|i| mark_size(i, 24)).collect::<Vec<_>>(), [22, 24, 24, 24]);
    }

    #[test]
    fn unknown_icon_renders_as_hidden_t() {
        let unknown = StartIcon::Other("star".into());
        assert_eq!(png(&unknown), png(&StartIcon::HiddenT));
        assert_eq!(mark_size(&unknown, 24), mark_size(&StartIcon::HiddenT, 24));
    }
}
