//! The picture of the icon: an MFD with its buttons, and a line on its screen.

use tiny_skia::{Color, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

/// The picture as Windows keeps it in a program: a header, then the pixels from the bottom to
/// the top, and a mask that says nothing, as the pixels know how clear they are.
pub fn image(size: u32) -> Vec<u8> {
    let picture = picture(size);
    let mask_line = size.div_ceil(32) * 4;
    let mut image = Vec::new();
    // The height is the one of the picture and the mask together.
    for number in [40, size, size * 2] {
        image.extend(number.to_le_bytes());
    }
    image.extend(1_u16.to_le_bytes());
    image.extend(32_u16.to_le_bytes());
    image.extend([0; 24]);
    let line = size as usize;
    for pixels in picture.pixels().chunks_exact(line).rev() {
        for pixel in pixels {
            let color = pixel.demultiply();
            image.extend([color.blue(), color.green(), color.red(), color.alpha()]);
        }
    }
    image.resize(image.len() + (mask_line * size) as usize, 0);
    image
}

fn picture(size: u32) -> Pixmap {
    let mut picture = Pixmap::new(size, size).expect("an icon has a size");
    // It is thought of as 16 by 16.
    let scale = Transform::from_scale(size as f32 / 16.0, size as f32 / 16.0);
    let mut rect = |[x, y, w, h]: [f32; 4], rgb: [u8; 3]| {
        let rect = Rect::from_xywh(x, y, w, h).expect("it is a rectangle");
        picture.fill_rect(rect, &paint(rgb), scale, None);
    };
    let (frame, button, screen) = ([58, 64, 72], [205, 210, 216], [8, 14, 12]);
    rect([0.0, 0.0, 16.0, 16.0], frame);
    for at in [4.0, 7.0, 10.0] {
        for place in [[at, 1.0], [at, 14.0]] {
            rect([place[0], place[1], 2.0, 1.0], button);
        }
        for place in [[1.0, at], [14.0, at]] {
            rect([place[0], place[1], 1.0, 2.0], button);
        }
    }
    rect([3.0, 3.0, 10.0, 10.0], screen);
    let mut line = PathBuilder::new();
    line.move_to(4.5, 10.5);
    line.line_to(8.0, 5.0);
    line.line_to(11.5, 10.5);
    let line = line.finish().expect("it is a line");
    let stroke = Stroke { width: 1.5, ..Stroke::default() };
    picture.stroke_path(&line, &paint([70, 230, 130]), &stroke, scale, None);
    picture
}

fn paint([r, g, b]: [u8; 3]) -> Paint<'static> {
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    paint.set_color(Color::from_rgba8(r, g, b, 255));
    paint
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_image_has_the_size_that_its_header_says() {
        for size in [16, 20, 24, 32, 48] {
            let image = image(size);
            let number = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap());
            assert_eq!([number(0), number(4), number(8)], [40, size, size * 2]);
            let mask = size.div_ceil(32) * 4 * size;
            assert_eq!(image.len() as u32, 40 + size * size * 4 + mask);
            // The first pixel is the corner at the bottom left, blue first.
            assert_eq!(image[40..44], [72, 64, 58, 255]);
        }
    }
}
