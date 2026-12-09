//! Add note area: the page shows wider by the area on its right, whatever its rotation.

use super::*;

/// Columns of a rendered page that hold a pixel darker than white, as fractions of its width.
fn inked_columns(r: &pdfcraft_render::RenderedPage) -> Vec<f64> {
    let (w, h) = (r.width as usize, r.height as usize);
    (0..w).filter(|x| (0..h).any(|y| r.rgba[(y * w + x) * 4] < 230)).map(|x| x as f64 / w as f64).collect()
}

#[test]
fn a_note_area_widens_the_shown_page_to_the_right_and_undo_takes_it_away() {
    for degrees in [0, 90, 180, 270] {
        let (mut s, id) = rotated_blank(degrees);
        let (w, h) = {
            let p = &s.get(id).unwrap().info.pages[0];
            (p.width, p.height)
        };
        s.apply(id, Edit::AddNoteArea { pages: vec![0], area: NoteArea { width: None, paper: NotePaper::Lined } }).unwrap();
        let p = &s.get(id).unwrap().info.pages[0];
        assert!((p.width - 2.0 * w).abs() < 0.5 && (p.height - h).abs() < 0.5, "rotation {degrees}: twice as wide, as tall");
        // The blank page stays white; the ruled area and its edge are on the right half.
        let inked = inked_columns(&render_page(&s, id));
        assert!(!inked.is_empty(), "rotation {degrees}: the area is drawn");
        assert!(inked.iter().all(|x| *x > 0.49), "rotation {degrees}: nothing is drawn on the page itself");
        assert!(inked.iter().any(|x| *x > 0.6), "rotation {degrees}: the rules reach into the area");
        assert_eq!(s.get(id).unwrap().can_undo(), Some("Add note area"));
        s.undo(id).unwrap();
        assert_eq!(s.get(id).unwrap().info.pages[0].width, w, "rotation {degrees}: undo restores the width");
    }
}

#[test]
fn a_note_area_keeps_the_text_of_the_page() {
    let (mut s, id) = session_with(2);
    s.apply(id, Edit::AddNoteArea { pages: vec![1], area: NoteArea { width: Some(100.0), paper: NotePaper::Squared } }).unwrap();
    assert_eq!(page_texts(&s, id), ["Page 1", "Page 2"]);
    let pages = &s.get(id).unwrap().info.pages;
    assert!(pages[1].width > pages[0].width, "only the chosen page widens");
}

#[test]
fn a_note_area_narrower_than_half_an_inch_is_refused() {
    let (mut s, id) = session_with(1);
    let before = s.get(id).unwrap().info.pages[0].width;
    assert!(s.apply(id, Edit::AddNoteArea { pages: vec![0], area: NoteArea { width: Some(5.0), paper: NotePaper::Blank } }).is_err());
    assert_eq!(s.get(id).unwrap().info.pages[0].width, before);
}
