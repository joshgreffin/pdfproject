//! Add note area: widen pages to the right, as they are shown, by an empty area to write notes
//! in, plain or with a ruled, squared or dotted paper pattern.
//!
//! The page's content, comments and links stay where they are in user space; only the page
//! boxes grow, on the side that shows as the right edge (so a page with `/Rotate` grows the right
//! way too), and the new area is painted white over anything the old media box held there. The
//! area is drawn as an artifact, tagged `NoteArea`, on top of the page's content, so the page's
//! own drawing can't cover it. Ink, text boxes and other comments then go on the wider page as on
//! any other.

use pdfcraft_cos::{Document, Object};

use crate::EditError;
use crate::marks::n;
use crate::place::{check, page_list, place_tagged};

/// The largest side a PDF page may have, in user-space units (ISO 32000-2 Annex C).
const MAX_PAGE_SIDE: f64 = 14_400.0;
/// The narrowest note area, in points: half an inch.
pub const MIN_NOTE_WIDTH: f64 = 36.0;
/// Margin between a pattern and the edges of the note area, in points.
const MARGIN: f64 = 28.0;
/// Ruled lines are 8 mm apart; the first sits this far below the top.
const RULE: f64 = 22.68;
const FIRST_RULE: f64 = 64.0;
/// Squares and dots are 5 mm apart.
const SQUARE: f64 = 14.17;

/// The paper pattern of a note area.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotePaper {
    /// Ruled lines, 8 mm apart.
    #[default]
    Lined,
    /// 5 mm squares.
    Squared,
    /// A 5 mm dot grid.
    Dotted,
    /// Plain white.
    Blank,
}

impl NotePaper {
    /// The name the automation interface takes.
    pub fn name(self) -> &'static str {
        match self {
            NotePaper::Lined => "lined",
            NotePaper::Squared => "squared",
            NotePaper::Dotted => "dotted",
            NotePaper::Blank => "blank",
        }
    }

    /// The paper named `name` ([`NotePaper::name`]).
    pub fn from_name(name: &str) -> Option<Self> {
        [NotePaper::Lined, NotePaper::Squared, NotePaper::Dotted, NotePaper::Blank].into_iter().find(|p| p.name() == name)
    }
}

/// What Add note area adds to each page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NoteArea {
    /// Width of the area in points; `None` is the page's own displayed width, so each page gets a
    /// note page of its own size beside it.
    pub width: Option<f64>,
    pub paper: NotePaper,
}

/// Widen `pages` (0-based) to the right, as each is shown, by a note area. Every page is checked
/// before any changes, so an error leaves the document as it was. Returns the pages' new displayed
/// widths in points.
pub fn add_note_area(doc: &mut Document, pages: &[usize], area: &NoteArea) -> Result<Vec<f64>, EditError> {
    let all = page_list(doc);
    check(pages, all.len())?;
    if pages.is_empty() {
        return Err(EditError::Invalid("choose at least one page".into()));
    }
    if let Some(w) = area.width
        && !(w.is_finite() && w >= MIN_NOTE_WIDTH)
    {
        return Err(EditError::Invalid(format!("the note area must be at least {MIN_NOTE_WIDTH} points wide")));
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut plan = Vec::new();
    for &i in pages {
        if !seen.insert(i) {
            continue;
        }
        let page = &all[i];
        let (dw, dh) = page.display_size(doc);
        let extra = area.width.unwrap_or(dw);
        let unit = page.user_unit(doc);
        let grow = extra / unit;
        let crop = page.crop(doc);
        let rotation = page.rotation(doc);
        let new_crop = widen(crop, rotation, grow);
        if new_crop[2] - new_crop[0] > MAX_PAGE_SIDE || new_crop[3] - new_crop[1] > MAX_PAGE_SIDE || !new_crop.iter().all(|v| v.is_finite()) {
            return Err(EditError::Invalid(format!("page {} would be larger than the {MAX_PAGE_SIDE} units a PDF page can be", i + 1)));
        }
        plan.push((i, page.obj, new_crop, (dw, dh), extra));
    }
    let mut widths = Vec::with_capacity(plan.len());
    for (i, obj, new_crop, (dw, dh), extra) in plan {
        let rect = Object::Array(new_crop.iter().map(|v| Object::Real(*v)).collect());
        doc.update_dict(obj, |d| {
            // The new media box is the visible region and the area; what the old media box held
            // outside the crop box was never shown and stays cut off.
            d.set(b"MediaBox".to_vec(), rect.clone());
            d.set(b"CropBox".to_vec(), rect);
            // The trim, bleed and art boxes default to the crop box: without them, a print or an
            // export that goes by them takes the notes along.
            for key in [&b"TrimBox"[..], &b"BleedBox"[..], &b"ArtBox"[..]] {
                d.remove(key);
            }
        })?;
        let page = page_list(doc).get(i).cloned().ok_or(EditError::NoSuchPage(i))?;
        let content = area_content(page.view_matrix(doc), dw, dh, extra, area.paper);
        place_tagged(doc, &page, "NoteArea", content.into_bytes(), false)?;
        widths.push(dw + extra);
    }
    Ok(widths)
}

/// `crop` grown by `grow` user-space units on the side a page turned clockwise by `rotation`
/// shows on its right.
fn widen(crop: [f64; 4], rotation: i64, grow: f64) -> [f64; 4] {
    let [x0, y0, x1, y1] = crop;
    match rotation {
        // Turned a quarter clockwise, the top edge shows on the right.
        90 => [x0, y0, x1, y1 + grow],
        180 => [x0 - grow, y0, x1, y1],
        270 => [x0, y0 - grow, x1, y1],
        _ => [x0, y0, x1 + grow, y1],
    }
}

/// The content stream of a note area `extra` points wide beside a page shown `dw × dh`, in the
/// widened page's display space (`matrix`, origin bottom-left, y up).
fn area_content(matrix: [f64; 6], dw: f64, dh: f64, extra: f64, paper: NotePaper) -> String {
    let mut s = String::from("q\n/Artifact <</Type /Layout>> BDC\n");
    s.push_str(&format!("{} {} {} {} {} {} cm\n", n(matrix[0]), n(matrix[1]), n(matrix[2]), n(matrix[3]), n(matrix[4]), n(matrix[5])));
    // Paint the area white, then a thin rule where the page ends.
    s.push_str(&format!("1 g\n{} 0 {} {} re f\n", n(dw), n(extra), n(dh)));
    s.push_str(&format!("0.75 G 0.6 w 0 J [] 0 d\n{} 0 m {} {} l S\n", n(dw), n(dw), n(dh)));
    let (left, right) = (dw + MARGIN, dw + extra - MARGIN);
    if right - left >= SQUARE && dh > 2.0 * MARGIN {
        match paper {
            NotePaper::Lined => {
                s.push_str("0.78 G 0.55 w\n");
                let mut top = FIRST_RULE;
                while top < dh - 24.0 {
                    let y = dh - top;
                    s.push_str(&format!("{} {} m {} {} l\n", n(left), n(y), n(right), n(y)));
                    top += RULE;
                }
                s.push_str("S\n");
            }
            NotePaper::Squared => {
                let cols = ((right - left) / SQUARE).floor();
                let rows = ((dh - 2.0 * MARGIN) / SQUARE).floor();
                let (x1, y_top) = (left + cols * SQUARE, dh - MARGIN);
                let y_bottom = y_top - rows * SQUARE;
                s.push_str("0.85 G 0.4 w\n");
                for c in 0..=cols as usize {
                    let x = left + c as f64 * SQUARE;
                    s.push_str(&format!("{} {} m {} {} l\n", n(x), n(y_bottom), n(x), n(y_top)));
                }
                for r in 0..=rows as usize {
                    let y = y_top - r as f64 * SQUARE;
                    s.push_str(&format!("{} {} m {} {} l\n", n(left), n(y), n(x1), n(y)));
                }
                s.push_str("S\n");
            }
            NotePaper::Dotted => {
                // A line of no length with round caps is a dot (ISO 32000-2 §8.5.3.2).
                s.push_str("0.7 G 1.4 w 1 J\n");
                let mut top = MARGIN;
                while top <= dh - MARGIN {
                    let y = dh - top;
                    let mut x = left;
                    while x <= right {
                        s.push_str(&format!("{} {} m {} {} l\n", n(x), n(y), n(x), n(y)));
                        x += SQUARE;
                    }
                    s.push_str("S\n");
                    top += SQUARE;
                }
            }
            NotePaper::Blank => {}
        }
    }
    s.push_str("EMC\nQ\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_displayed_right_edge_grows_for_every_rotation() {
        let crop = [0.0, 0.0, 100.0, 200.0];
        // Turned by `r`, the widened box shows wider, not taller.
        for r in [0, 90, 180, 270] {
            let w = widen(crop, r, 50.0);
            let (uw, uh) = (w[2] - w[0], w[3] - w[1]);
            let (shown_w, shown_h) = if r % 180 == 0 { (uw, uh) } else { (uh, uw) };
            let (old_w, old_h) = if r % 180 == 0 { (100.0, 200.0) } else { (200.0, 100.0) };
            assert!(shown_w > old_w && (shown_h - old_h).abs() < 1e-9, "rotation {r}");
        }
    }

    #[test]
    fn every_pattern_draws_inside_the_note_area() {
        for paper in [NotePaper::Lined, NotePaper::Squared, NotePaper::Dotted] {
            let s = area_content([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 300.0, 400.0, 200.0, paper);
            let xs: Vec<f64> = s
                .lines()
                .filter(|l| l.ends_with(" l"))
                .flat_map(|l| {
                    let v: Vec<f64> = l.split_whitespace().filter_map(|t| t.parse().ok()).collect();
                    [v[0], v[2]]
                })
                .collect();
            assert!(!xs.is_empty(), "{paper:?} draws something");
            assert!(xs.iter().all(|x| *x > 300.0 && *x < 500.0), "{paper:?} stays right of the page");
        }
    }
}
