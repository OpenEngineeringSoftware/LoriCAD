//! Plot files: a layout written as SVG or PDF (vector, millimetres, 1:1).
//!
//! The geometry is `loricad_core::plot`; this only writes it. The PDF is
//! hand-written (one page, stroked paths), which every viewer and printer
//! accepts and needs no dependency.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use loricad_core::plot::{
    plot_page, Painted, PlotError, PlotFill, PlotPath, PlotPicture, PlotSheet, PlotSpace,
};
use loricad_core::Document;

use crate::plot_picture::{prepare, PRINT_PIXELS_PER_MM};

use crate::{write_atomically, FileError, PlotFolders};

/// What SVG draws for a hairline, which it has no width for, in millimetres.
const HAIRLINE_MM: f64 = 0.05;

/// Points per millimetre in a PDF.
const POINTS_PER_MM: f64 = 72.0 / 25.4;

/// The name and extension of a PDF plot file.
pub fn pdf_filter() -> (&'static str, &'static [&'static str]) {
    ("PDF file", &["pdf"])
}

/// The name and extension of an SVG plot file.
pub fn svg_filter() -> (&'static str, &'static [&'static str]) {
    ("SVG file", &["svg"])
}

/// Write the Model tab or a layout to `path` as PDF or SVG, as its extension says. Returns
/// what the plot could not show faithfully.
pub fn plot_cancellable(
    path: &Path,
    document: &Document,
    space: PlotSpace,
    folders: &PlotFolders,
    cancelled: &AtomicBool,
) -> Result<Vec<String>, FileError> {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    // A file is read, not fed through a printer: its page is turned the way
    // the plot is.
    let pens = folders.pens(document, space);
    let mut sheet = plot_page(document, space, pens.as_ref()).map_err(|e| match e {
        PlotError::NoLayout | PlotError::Invalid(_) => FileError::Invalid(e.to_string()),
        PlotError::TooDetailed
        | PlotError::HatchTooDense
        | PlotError::UnsupportedArea
        | PlotError::ResourceLimit => FileError::Unsupported(e.to_string()),
    })?;
    crate::plot_picture::check_pictures(&mut sheet, folders.drawing.as_deref());
    let bytes = match extension.as_deref() {
        Some("pdf") => pdf(&sheet),
        Some("svg") => svg(&sheet).into_bytes(),
        _ => return Err(FileError::UnknownFormat(path.to_owned())),
    };
    write_atomically(path, &bytes, cancelled)?;
    Ok(sheet.notes)
}

/// A number with at most three decimals and no trailing zeros.
fn num(v: f64) -> String {
    let text = format!("{v:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

fn hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

/// The sheet as an SVG document, millimetres, white paper, Y flipped to up.
pub fn svg(sheet: &PlotSheet) -> String {
    svg_document(sheet, true)
}

pub(crate) fn svg_artwork(sheet: &PlotSheet) -> String {
    svg_document(sheet, false)
}

fn svg_document(sheet: &PlotSheet, paper: bool) -> String {
    let (w, h) = (num(sheet.width), num(sheet.height));
    let mut out = String::new();
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">"
    );
    if paper {
        let _ = writeln!(out, "<rect width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>");
    }
    let _ = writeln!(out, "<g transform=\"translate(0 {h}) scale(1 -1)\" fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\">");
    for (i, picture) in sheet.pictures.iter().enumerate().filter(|(_, p)| !p.over) {
        svg_picture(&mut out, sheet, picture, i);
    }
    for item in sheet.paint_order() {
        match item {
            Painted::Path(path) => {
                let points: Vec<String> = path
                    .points
                    .iter()
                    .map(|p| format!("{},{}", num(p.x), num(p.y)))
                    .collect();
                let tag = if path.closed { "polygon" } else { "polyline" };
                let _ = writeln!(
                    out,
                    "<{tag} points=\"{}\" stroke=\"{}\" stroke-width=\"{}\"/>",
                    points.join(" "),
                    hex(path.rgb),
                    num(path.width.max(HAIRLINE_MM))
                );
            }
            Painted::Fill(fill) => {
                let mut d = String::new();
                for contour in &fill.contours {
                    for (i, p) in contour.iter().enumerate() {
                        let verb = if i == 0 { "M" } else { "L" };
                        let _ = write!(d, "{verb}{},{} ", num(p.x), num(p.y));
                    }
                    d.push_str("Z ");
                }
                let _ = writeln!(
                    out,
                    "<path d=\"{}\" fill=\"{}\" fill-rule=\"nonzero\" stroke=\"none\"/>",
                    d.trim_end(),
                    hex(fill.rgb)
                );
            }
        }
    }
    for (i, picture) in sheet.pictures.iter().enumerate().filter(|(_, p)| p.over) {
        svg_picture(&mut out, sheet, picture, i);
    }
    out.push_str("</g>\n</svg>\n");
    out
}

/// One picture as an SVG `image`: its pixels as an embedded PNG, placed by
/// the same two steps as in the PDF, cut to the window it paints on.
fn svg_picture(out: &mut String, sheet: &PlotSheet, picture: &PlotPicture, index: usize) {
    let Some(ready) = prepare(sheet, picture, PRINT_PIXELS_PER_MM) else {
        return;
    };
    let Some(png) = encode_rgba(ready.width, ready.height, &ready.rgba) else {
        return;
    };
    let (w, h) = (f64::from(picture.size_px.0), f64::from(picture.size_px.1));
    let (u, v, o) = (picture.u, picture.v, picture.origin);
    let window = picture.window;
    let _ = writeln!(
        out,
        "<clipPath id=\"picture{index}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath>",
        num(window.min.x),
        num(window.min.y),
        num(window.max.x - window.min.x),
        num(window.max.y - window.min.y)
    );
    // The unit square, rows from the top, to the sheet.
    let _ = writeln!(
        out,
        "<g clip-path=\"url(#picture{index})\"><image width=\"1\" height=\"1\" preserveAspectRatio=\"none\" transform=\"matrix({} {} {} {} {} {})\" href=\"data:image/png;base64,{}\"/></g>",
        num(u.x * w),
        num(u.y * w),
        num(-v.x * h),
        num(-v.y * h),
        num(o.x + v.x * h),
        num(o.y + v.y * h),
        base64(&png)
    );
}

/// RGBA pixels (straight alpha) as a PNG.
fn encode_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let size = tiny_skia::IntSize::from_wh(width, height)?;
    let mut data = rgba.to_vec();
    for pixel in data.as_chunks_mut::<4>().0 {
        let a = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * a + 127) / 255) as u8;
        }
    }
    tiny_skia::Pixmap::from_vec(data, size)?.encode_png().ok()
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// A picture's two PDF streams: its colour and, when it has any clear
/// pixel, its alpha as a soft mask.
struct PdfPicture {
    width: u32,
    height: u32,
    colour: Vec<u8>,
    alpha: Option<Vec<u8>>,
}

fn pdf_picture(sheet: &PlotSheet, picture: &PlotPicture) -> Option<PdfPicture> {
    let ready = prepare(sheet, picture, PRINT_PIXELS_PER_MM)?;
    let colour: Vec<u8> = ready
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let opaque = ready.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
    let alpha = (!opaque).then(|| ready.rgba.as_chunks::<4>().0.iter().map(|p| p[3]).collect());
    Some(PdfPicture {
        width: ready.width,
        height: ready.height,
        colour: miniz_oxide::deflate::compress_to_vec_zlib(&colour, 6),
        alpha: alpha.map(|a: Vec<u8>| miniz_oxide::deflate::compress_to_vec_zlib(&a, 6)),
    })
}

/// A PDF object holding a stream: its dictionary entries, then the data.
fn pdf_stream(entries: &str, data: &[u8]) -> Vec<u8> {
    let mut object = format!("<< {entries} /Length {} >>\nstream\n", data.len()).into_bytes();
    object.extend_from_slice(data);
    object.extend_from_slice(b"\nendstream");
    object
}

/// The sheet as a one-page PDF.
pub fn pdf(sheet: &PlotSheet) -> Vec<u8> {
    let mut content = format!("q\n{0:.6} 0 0 {0:.6} 0 0 cm\n1 J 1 j\n", POINTS_PER_MM);
    // Pictures go under the lines or over them; each takes one or two
    // objects after the page's four.
    let mut over = String::new();
    let mut images: Vec<Vec<u8>> = Vec::new();
    let mut names = String::new();
    for picture in &sheet.pictures {
        let Some(made) = pdf_picture(sheet, picture) else {
            continue;
        };
        let id = 5 + images.len();
        let mask = made.alpha.as_ref().map(|_| id + 1);
        let smask = mask.map_or(String::new(), |m| format!(" /SMask {m} 0 R"));
        images.push(pdf_stream(
            &format!(
                "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Interpolate true /Filter /FlateDecode{smask}",
                made.width, made.height
            ),
            &made.colour,
        ));
        if let Some(alpha) = &made.alpha {
            images.push(pdf_stream(
                &format!(
                    "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode",
                    made.width, made.height
                ),
                alpha,
            ));
        }
        let name = format!("Im{id}");
        let _ = write!(names, "/{name} {id} 0 R ");
        let (w, h) = (f64::from(picture.size_px.0), f64::from(picture.size_px.1));
        let (u, v, o, win) = (picture.u, picture.v, picture.origin, picture.window);
        let target = if picture.over {
            &mut over
        } else {
            &mut content
        };
        let _ = writeln!(
            target,
            "q\n{} {} {} {} re W n\n{} {} {} {} {} {} cm\n/{name} Do\nQ",
            num(win.min.x),
            num(win.min.y),
            num(win.max.x - win.min.x),
            num(win.max.y - win.min.y),
            num(u.x * w),
            num(u.y * w),
            num(v.x * h),
            num(v.y * h),
            num(o.x),
            num(o.y)
        );
    }
    for item in sheet.paint_order() {
        match item {
            Painted::Path(path) => content.push_str(&pdf_path(path)),
            Painted::Fill(fill) => content.push_str(&pdf_fill(fill)),
        }
    }
    content.push_str(&over);
    content.push_str("Q\n");
    let (w, h) = (sheet.width * POINTS_PER_MM, sheet.height * POINTS_PER_MM);
    let resources = if names.is_empty() {
        "<< >>".to_owned()
    } else {
        format!("<< /XObject << {names}>> >>")
    };
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources {resources} /Contents 4 0 R >>",
            num(w),
            num(h)
        )
        .into_bytes(),
        format!(
            "<< /Length {} >>\nstream\n{content}endstream",
            content.len()
        )
        .into_bytes(),
    ];
    objects.extend(images);
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn pdf_fill(fill: &PlotFill) -> String {
    let [r, g, b] = fill.rgb.map(|c| f64::from(c) / 255.0);
    let mut out = format!("{} {} {} rg\n", num(r), num(g), num(b));
    for contour in &fill.contours {
        for (i, p) in contour.iter().enumerate() {
            let verb = if i == 0 { "m" } else { "l" };
            let _ = writeln!(out, "{} {} {verb}", num(p.x), num(p.y));
        }
        out.push_str("h\n");
    }
    out.push_str("f\n");
    out
}

fn pdf_path(path: &PlotPath) -> String {
    let Some((first, rest)) = path.points.split_first() else {
        return String::new();
    };
    let [r, g, b] = path.rgb.map(|c| f64::from(c) / 255.0);
    let mut out = format!(
        "{} {} {} RG\n{} w\n{} {} m\n",
        num(r),
        num(g),
        num(b),
        num(path.width),
        num(first.x),
        num(first.y)
    );
    for p in rest {
        let _ = writeln!(out, "{} {} l", num(p.x), num(p.y));
    }
    out.push_str(if path.closed { "s\n" } else { "S\n" });
    out
}

#[cfg(test)]
mod tests {
    use loricad_core::Point;

    use super::*;

    fn sheet() -> PlotSheet {
        PlotSheet {
            pictures: Vec::new(),
            folder: None,
            width: 297.0,
            height: 210.0,
            paths: vec![
                PlotPath {
                    points: vec![Point::new(10.0, 10.5), Point::new(100.25, 20.0)],
                    closed: false,
                    rgb: [0, 0, 0],
                    width: 0.25,
                },
                PlotPath {
                    points: vec![
                        Point::new(0.0, 0.0),
                        Point::new(5.0, 0.0),
                        Point::new(5.0, 5.0),
                    ],
                    closed: true,
                    rgb: [200, 30, 30],
                    width: 0.5,
                },
            ],
            fills: vec![PlotFill {
                after: usize::MAX,
                role: loricad_core::plot::FillRole::Ink,
                contours: vec![vec![
                    Point::new(0.0, 0.0),
                    Point::new(4.0, 0.0),
                    Point::new(4.0, 4.0),
                ]],
                rgb: [1, 2, 3],
            }],
            notes: Vec::new(),
        }
    }

    #[test]
    fn fills_are_written_as_nonzero_paths_in_both_formats() {
        let text = svg(&sheet());
        assert!(text.contains(
            "<path d=\"M0,0 L4,0 L4,4 Z\" fill=\"#010203\" fill-rule=\"nonzero\" stroke=\"none\"/>"
        ));
        let bytes = pdf(&sheet());
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("0.004 0.008 0.012 rg\n0 0 m\n4 0 l\n4 4 l\nh\nf\n"));
    }

    #[test]
    fn numbers_are_short_and_never_negative_zero() {
        assert_eq!(num(0.25), "0.25");
        assert_eq!(num(100.0), "100");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(1.23456), "1.235");
    }

    #[test]
    fn svg_is_millimetres_with_one_element_per_path() {
        let text = svg(&sheet());
        assert!(text.contains("width=\"297mm\" height=\"210mm\" viewBox=\"0 0 297 210\""));
        assert_eq!(text.matches("<polyline").count(), 1);
        assert_eq!(text.matches("<polygon").count(), 1);
        assert!(text.contains("points=\"10,10.5 100.25,20\""));
        assert!(text.contains("stroke=\"#c81e1e\" stroke-width=\"0.5\""));
    }

    #[test]
    fn pdf_has_a_valid_cross_reference_table() {
        let bytes = pdf(&sheet());
        let text = String::from_utf8_lossy(&bytes).into_owned();
        assert!(text.starts_with("%PDF-1.4") && text.trim_end().ends_with("%%EOF"));
        let start: usize = text
            .rsplit("startxref\n")
            .next()
            .and_then(|t| t.lines().next())
            .and_then(|n| n.parse().ok())
            .expect("startxref");
        assert!(text[start..].starts_with("xref\n0 5\n"));
        let table: Vec<&str> = text[start..].lines().skip(3).take(4).collect();
        for (i, entry) in table.iter().enumerate() {
            let offset: usize = entry[..10].parse().unwrap();
            assert!(
                text[offset..].starts_with(&format!("{} 0 obj", i + 1)),
                "entry {i} points at its object"
            );
        }
        // The page is A4 landscape in points and the stream's length is right.
        assert!(text.contains("/MediaBox [0 0 841.89 595.276]"), "{text}");
        let stream = text
            .split("\nstream\n")
            .nth(1)
            .unwrap()
            .split("endstream")
            .next()
            .unwrap();
        assert!(text.contains(&format!("/Length {}", stream.len())));
        assert!(stream.contains("10 10.5 m\n100.25 20 l\nS"));
        assert!(stream.contains("0.784 0.118 0.118 RG\n0.5 w"));
        assert!(stream.contains("s\n"), "closed path is closed");
    }

    #[test]
    fn plotting_writes_the_file_and_refuses_other_extensions() {
        let dir = std::env::temp_dir().join(format!("loricad-plot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut document = Document::default();
        // AutoCAD's landscape: A4 that feeds portrait, the plot turned a
        // quarter on it. The file's page is landscape, the way it is read.
        document.add(loricad_core::Entity::Line {
            start: loricad_core::Point::new(0.0, 0.0),
            end: loricad_core::Point::new(400.0, 200.0),
        });
        let mut model = document.model_plot().clone();
        (model.paper_width_mm, model.paper_height_mm) = (210.0, 297.0);
        model.rotation = loricad_core::PlotRotation::CounterClockwise90;
        document.set_model_plot(model);
        let landscape = dir.join("model.pdf");
        let never = AtomicBool::new(false);
        plot_cancellable(
            &landscape,
            &document,
            PlotSpace::Model,
            &PlotFolders::default(),
            &never,
        )
        .unwrap();
        let text = String::from_utf8_lossy(&std::fs::read(&landscape).unwrap()).into_owned();
        assert!(text.contains("/MediaBox [0 0 841.89 595.276]"), "{text}");
        std::fs::remove_file(&landscape).unwrap();
        let id = document.allocate_layout_id();
        document.set_layouts(vec![loricad_core::Layout {
            id,
            name: "A".into(),
            width: 297.0,
            height: 210.0,
            plot: loricad_core::PlotSettings::for_layout(297.0, 210.0),
            paper_frozen: Vec::new(),
        }]);
        for name in ["sheet.pdf", "sheet.SVG"] {
            let path = dir.join(name);
            assert_eq!(
                plot_cancellable(
                    &path,
                    &document,
                    PlotSpace::Layout(id),
                    &PlotFolders::default(),
                    &never
                )
                .unwrap(),
                Vec::<String>::new()
            );
            assert!(std::fs::metadata(&path).unwrap().len() > 100);
        }
        assert!(matches!(
            plot_cancellable(
                &dir.join("sheet.png"),
                &document,
                PlotSpace::Layout(id),
                &PlotFolders::default(),
                &never
            ),
            Err(FileError::UnknownFormat(_))
        ));
        assert!(matches!(
            plot_cancellable(
                &dir.join("x.pdf"),
                &document,
                PlotSpace::Layout(loricad_core::LayoutId(99)),
                &PlotFolders::default(),
                &never
            ),
            Err(FileError::Invalid(_))
        ));
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            2,
            "no temporary left"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
