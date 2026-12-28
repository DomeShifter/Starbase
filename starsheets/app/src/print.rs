//! File › Print (card 648): the shared print screen for a spreadsheet. The preview and the PDF come from the
//! engine's one print job, so what is seen is what is printed. A sheet whose file says nothing of printing
//! starts fitted to the paper's width; one that does prints as its file says. The choices are kept until
//! another spreadsheet is opened, and nothing of them goes into the file.

use std::sync::Arc;

use egui::{TextureId, Ui, Vec2, vec2};
use gridcraft_engine::Session;
use gridcraft_engine::cmd::print::{PrintDefaults, PrintJob, paper_size, print_range as printed_cells};
use gridcraft_engine::core::RangeRef;
use gridcraft_engine::model::{Orientation, PrintSettings, Sheet, Visibility, Workbook};
use gridcraft_ui_egui::SheetApp;
use gridcraft_ui_egui::print_preview::PagePreview;
use serde_json::{Value, json};
use starbase_design::browser_print::{FAILED, OWNER};
use starbase_design::ui::{Look, PrintAct, PrintScreen, PrintSource, message_bar};
use starbase_design::ui::{print_choice, print_note, print_pair, print_range, print_tick};

use crate::pdf_wait::{BAR, LONGEST, WebFonts};

/// Said when Save as PDF could not make the file.
const NOT_SAVED: &str = "Couldn't make the PDF, try again";
pub(crate) const NOT_ADDED: &str = "Not added: go back from Print first, then drop it again.";
const EMPTY_SHEET: &str = "There is nothing to print on this sheet";
const EMPTY_FILE: &str = "There is nothing to print in this spreadsheet";
const EACH_ITS_OWN: &str = "As set on each sheet";
const PREPARING: &str = "Preparing to print…";
const CUT: &str = "A print can have 2,000 pages at most, so the pages after those are left out.";
/// Below this the page says that its letters are small, in percent.
const SMALL: f64 = 50.0;
/// Seconds between two looks whether the fonts have come.
const LOOK_AGAIN: f64 = 0.25;
pub(crate) const REQUEST: &str = "starsheets_print_asked";

const PAPERS: [(&str, &str); 4] = [("A4", "A4"), ("Letter", "Letter"), ("A3", "A3"), ("Legal", "Legal")];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum What {
    #[default]
    Sheet,
    Cells,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Size {
    Width,
    Page,
    Actual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Margins {
    Standard,
    Wide,
    Narrow,
}

impl Margins {
    const ALL: [(Margins, &str); 3] = [(Margins::Standard, "Normal"), (Margins::Wide, "Wide"), (Margins::Narrow, "Narrow")];

    /// Left, right, top, bottom, header and footer in inches, as Excel's three.
    fn inches(self) -> [f32; 6] {
        match self {
            Margins::Standard => [0.7, 0.7, 0.75, 0.75, 0.3, 0.3],
            Margins::Wide => [1.0, 1.0, 1.0, 1.0, 0.5, 0.5],
            Margins::Narrow => [0.25, 0.25, 0.75, 0.75, 0.3, 0.3],
        }
    }
}

/// The rows that come back at the top of every page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Repeat {
    Nothing,
    Frozen,
    First,
}

/// What the person chose. `None`: as the sheet has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Choices {
    pub what: What,
    /// Only the pages of `typed`.
    pub some: bool,
    pub typed: String,
    pub paper: Option<&'static str>,
    pub landscape: Option<bool>,
    pub size: Option<Size>,
    pub margins: Option<Margins>,
    pub repeat: Option<Repeat>,
    pub gridlines: Option<bool>,
    pub headings: Option<bool>,
    /// Also what is outside the file's print area.
    pub whole: bool,
}

impl Choices {
    /// For the engine's print command. Without a choice nothing is said, so that the file decides.
    fn params(&self, own: &Own, cells: RangeRef) -> Value {
        let mut p = json!({});
        let mut set = |k: &str, v: Value| p[k] = v;
        match self.what {
            What::Sheet => {}
            What::Cells => set("range", json!(cells.a1())),
            What::All => set("sheets", json!("all")),
        }
        if let Some(paper) = self.paper {
            set("paper", json!(paper));
        }
        if let Some(on) = self.landscape {
            set("orientation", json!(if on { "landscape" } else { "portrait" }));
        }
        match self.size {
            None => {}
            Some(Size::Width) => {
                set("fitWidth", json!(1));
                set("fitHeight", json!(0));
            }
            Some(Size::Page) => set("fitToPage", json!(true)),
            Some(Size::Actual) => set("scale", json!(100)),
        }
        if let Some(m) = self.margins {
            let [left, right, top, bottom, header, footer] = m.inches();
            set("margins", json!({"left": left, "right": right, "top": top, "bottom": bottom, "header": header, "footer": footer}));
        }
        match (self.repeat, own.frozen) {
            (Some(Repeat::Nothing), _) => set("titleRows", json!("")),
            (Some(Repeat::First), _) => set("titleRows", json!("1:1")),
            (Some(Repeat::Frozen), Some(rows)) => set("titleRows", json!(format!("1:{rows}"))),
            (Some(Repeat::Frozen), None) | (None, _) => {}
        }
        if let Some(on) = self.gridlines {
            set("gridlines", json!(on));
        }
        if let Some(on) = self.headings {
            set("headings", json!(on));
        }
        if self.whole {
            set("printArea", json!(""));
        }
        p
    }
}

/// How the sheets print when nothing is chosen: from the file, or our start when it says nothing. `Err`: what to
/// call it, where it is none of the choices.
struct Own {
    paper: Result<&'static str, String>,
    landscape: Result<bool, String>,
    size: Result<Size, String>,
    margins: Result<Margins, String>,
    repeat: Result<Repeat, String>,
    /// `Err`: some of the sheets have it.
    gridlines: Result<bool, String>,
    headings: Result<bool, String>,
    /// How many rows are frozen, on every sheet alike.
    frozen: Option<u32>,
    /// The cells the file wants printed, when it names some: of the sheet, or `None` for several sheets.
    area: Option<Option<RangeRef>>,
}

impl Own {
    fn of(sheets: &[(&Sheet, PrintSettings)]) -> Own {
        let frozen = |sh: &Sheet| sh.freeze.map(|f| f.0).filter(|r| *r > 0);
        let all_frozen = same(sheets, |(sh, _)| frozen(sh).ok_or_else(String::new)).ok();
        let area = sheets.iter().find_map(|(_, s)| s.print_area);
        let ticked = |has: fn(&PrintSettings) -> bool| if sheets.is_empty() { Ok(false) } else { same(sheets, |(_, s)| Ok(has(s))) };
        Own {
            paper: same(sheets, |(_, s)| {
                let size = paper_size(&s.paper);
                PAPERS.iter().map(|p| p.0).find(|p| paper_size(p) == size).ok_or_else(|| as_in_the_file(&s.paper))
            }),
            landscape: same(sheets, |(_, s)| Ok(s.orientation == Orientation::Landscape)),
            size: same(sheets, |(_, s)| match (s.fit_to, s.scale) {
                (Some((1, 0)), _) => Ok(Size::Width),
                (Some((1, 1)), _) => Ok(Size::Page),
                (Some((w, h)), _) => Err(as_in_the_file(&match (w, h) {
                    (0, h) => format!("{h} pages high"),
                    (w, 0) => format!("{w} pages wide"),
                    (w, h) => format!("{w} by {h} pages"),
                })),
                (None, 100) => Ok(Size::Actual),
                (None, scale) => Err(as_in_the_file(&format!("{scale}%"))),
            }),
            margins: same(sheets, |(_, s)| {
                let like = |m: &Margins| m.inches().iter().zip(s.margins).take(4).all(|(a, b)| (a - b).abs() < 0.01);
                Margins::ALL.iter().map(|m| m.0).find(like).ok_or_else(|| "As in the file".to_string())
            }),
            repeat: same(sheets, |(sh, s)| match s.title_rows {
                None => Ok(Repeat::Nothing),
                Some((0, last)) if frozen(sh) == Some(last + 1) => Ok(Repeat::Frozen),
                Some((0, 0)) => Ok(Repeat::First),
                Some((first, last)) => Err(as_in_the_file(&rows(first + 1, last + 1))),
            })
            // Each its own frozen rows, and not as many.
            .and_then(|r| if r == Repeat::Frozen && all_frozen.is_none() { Err(EACH_ITS_OWN.into()) } else { Ok(r) }),
            gridlines: ticked(|s| s.gridlines),
            headings: ticked(|s| s.headings),
            frozen: all_frozen,
            area: area.map(|a| (sheets.len() == 1).then_some(a)),
        }
    }
}

fn as_in_the_file(how: &str) -> String {
    format!("As in the file ({how})")
}

fn rows(first: u32, last: u32) -> String {
    if first == last { format!("row {first}") } else { format!("rows {first}-{last}") }
}

/// What all of these sheets have, or that they differ.
fn same<S, T: PartialEq>(sheets: &[S], of: impl Fn(&S) -> Result<T, String>) -> Result<T, String> {
    let mut all = sheets.iter().map(of);
    let first = all.next().unwrap_or_else(|| Err(String::new()));
    if all.all(|other| other == first) { first } else { Err(EACH_ITS_OWN.into()) }
}

/// The pages for one set of choices.
struct Laid {
    choices: Choices,
    own: Own,
    params: Value,
    job: Result<PrintJob, String>,
    /// The smallest and the largest size anything prints at, in percent.
    scale: (f64, f64),
    /// The most pages one sheet has beside each other, and in all.
    across: usize,
    of_one_sheet: usize,
    landscape: bool,
}

/// The fonts of the spreadsheet that are still on their way.
#[derive(Default)]
struct Wait {
    since: Option<f64>,
    looked: f64,
    missing: Option<usize>,
    /// The page waits for them. Not for longer than [`LONGEST`].
    on: bool,
}

/// The screen while it is open. It holds the spreadsheet as it was when it opened: what is seen is what prints,
/// also when somebody else changes a cell meanwhile.
struct Open {
    screen: PrintScreen,
    /// A copy of its own (the sheets in it are shared): which sheet is active can be changed in a workbook that
    /// others hold too, and somebody else's change on another sheet does that.
    wb: Arc<Workbook>,
    /// The open workbook it was copied from, only to see whether that has changed since.
    copied_from: Arc<Workbook>,
    title: String,
    path: String,
    uid: u64,
    file: Option<String>,
    cells: RangeRef,
    /// More than one block is selected, of which the last prints.
    more_blocks: bool,
    changed: bool,
    fonts: Wait,
    laid: Option<Laid>,
    /// The page in view.
    preview: Option<(usize, PagePreview)>,
    /// Pages drawn for the screen (tests count them).
    drawn: u32,
}

impl Open {
    fn new(app: &SheetApp, file: Option<String>) -> Option<Self> {
        let d = app.session.active()?;
        Some(Open {
            screen: PrintScreen::default(),
            wb: Arc::new((*d.wb).clone()),
            copied_from: d.wb.clone(),
            title: d.display_title(),
            path: d.path.clone().unwrap_or_default(),
            uid: d.uid,
            file,
            cells: d.selection.ranges.last().copied().unwrap_or(RangeRef::cell(d.selection.active)),
            more_blocks: d.selection.ranges.len() > 1,
            changed: false,
            fonts: Wait::default(),
            laid: None,
            preview: None,
            drawn: 0,
        })
    }

    fn sheets(&self, what: What) -> Vec<&Sheet> {
        match what {
            What::Sheet | What::Cells => self.wb.active().into_iter().collect(),
            What::All => self.wb.sheets.iter().filter(|s| s.visibility == Visibility::Visible && printed_cells(s).is_some()).map(|s| &**s).collect(),
        }
    }

    /// The print of `params`: the one way for what is seen, printed and saved.
    fn job(&self, session: &Session, choices: &Choices, params: &Value) -> Result<PrintJob, String> {
        let mut options = session.print_options(params, "file.print").map_err(|e| {
            log::error!("pages to print: {e}");
            FAILED.to_string()
        })?;
        if choices.some {
            let all = PrintJob::new(&self.wb, &options, &self.title, &self.path).all_pages();
            let pages = starbase_design::page_range::read(&choices.typed, all, "page", "pages")?;
            options.pages = Some(pages.into_iter().map(|p| (p + 1, p + 1)).collect());
        }
        Ok(PrintJob::new(&self.wb, &options, &self.title, &self.path))
    }

    /// The pages for `choices`; laid out again only when a choice changed.
    fn lay(&mut self, session: &Session, choices: &Choices) {
        if self.laid.as_ref().is_some_and(|l| l.choices == *choices) {
            return;
        }
        self.preview = None;
        let usual = session.print_options(&json!({}), "file.print").unwrap_or_default();
        let sheets = self.sheets(choices.what);
        let with: Vec<(&Sheet, PrintSettings)> = sheets.iter().map(|sh| (*sh, usual.settings(sh))).collect();
        let own = Own::of(&with);
        let params = choices.params(&own, self.cells);
        let job = if sheets.iter().all(|sh| printed_cells(sh).is_none()) {
            Err(if choices.what == What::All { EMPTY_FILE } else { EMPTY_SHEET }.to_string())
        } else {
            self.job(session, choices, &params)
        };
        let mut laid = Laid {
            landscape: choices.landscape.unwrap_or(own.landscape == Ok(true)),
            choices: choices.clone(),
            own,
            params,
            job,
            scale: (100.0, 100.0),
            across: 1,
            of_one_sheet: 1,
        };
        if let Ok(job) = &laid.job {
            let (mut smallest, mut largest) = (f64::MAX, 0.0_f64);
            // The sheet these pages are of, with the columns seen.
            let (mut sheet, mut columns, mut pages) = (Value::Null, Vec::new(), 0);
            for i in 0..job.page_count() {
                let Some(info) = job.page_info(&self.wb, i) else { continue };
                let scale = info["scale"].as_f64().unwrap_or(100.0);
                (smallest, largest) = (smallest.min(scale), largest.max(scale));
                if info["sheet"] != sheet {
                    (sheet, columns, pages) = (info["sheet"].clone(), Vec::new(), 0);
                }
                pages += 1;
                if !columns.contains(&info["columns"]) {
                    columns.push(info["columns"].clone());
                }
                laid.across = laid.across.max(columns.len());
                laid.of_one_sheet = laid.of_one_sheet.max(pages);
            }
            if largest > 0.0 {
                laid.scale = (smallest, largest);
            }
        }
        self.laid = Some(laid);
    }

    /// Looks now and then whether the fonts of the spreadsheet have come; the pages are laid out again with each.
    fn look_for_fonts(&mut self, ctx: &egui::Context, fonts: &WebFonts) {
        let now = ctx.input(|i| i.time);
        let first = self.fonts.since.is_none();
        let since = *self.fonts.since.get_or_insert(now);
        if self.fonts.missing == Some(0) || (!first && now - self.fonts.looked < LOOK_AGAIN) {
            if self.fonts.missing != Some(0) {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(LOOK_AGAIN));
            }
            return;
        }
        self.fonts.looked = now;
        let names = SheetApp::fonts_of(&self.wb);
        if first {
            fonts.try_failed_again(&names, ctx);
        }
        let coming = fonts.coming(&names, ctx);
        if self.fonts.missing.replace(coming) != Some(coming) {
            (self.laid, self.preview) = (None, None);
        }
        self.fonts.on = coming > 0 && now - since < LONGEST;
        if coming > 0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(LOOK_AGAIN));
        }
    }
}

/// A field for something the file may have set: its own value is named when it is none of `options`.
fn field<T: Copy + PartialEq>(ui: &mut Ui, look: &Look, name: &str, options: &[(T, &str)], own: &Result<T, String>, set: &mut Option<T>) {
    let mut list: Vec<(Option<T>, &str)> = options.iter().map(|(v, words)| (Some(*v), *words)).collect();
    if let Err(words) = own {
        list.push((None, words));
    }
    let own = own.as_ref().ok().copied();
    let mut now = set.or(own);
    if print_choice(ui, look, name, &list, &mut now) {
        *set = now.filter(|_| now != own);
    }
}

/// Where only some sheets have it the box is ticked: it can be taken off, and put on for every sheet.
fn tick(ui: &mut Ui, look: &Look, name: &str, own: &Result<bool, String>, set: &mut Option<bool>) {
    let own = own.as_ref().ok().copied();
    let mut on = set.or(own).unwrap_or(true);
    if print_tick(ui, look, name, &mut on).changed() {
        *set = Some(on).filter(|_| own != Some(on));
    }
}

/// Whole percents, and never 100 for what is made a little smaller.
fn percent(scale: f64) -> String {
    format!("{}%", (scale + 0.01).floor())
}

struct Source<'a> {
    open: &'a mut Open,
    choices: &'a mut Choices,
    session: &'a Session,
}

impl Source<'_> {
    /// How large it prints, and what helps when that is too small to read.
    fn size_words(laid: &Laid) -> Option<String> {
        laid.job.as_ref().ok()?;
        let (smallest, largest) = laid.scale;
        let mut words = Vec::new();
        if smallest < largest {
            words.push(format!("Printed at {} to {}.", percent(smallest), percent(largest)));
        } else if smallest != 100.0 {
            words.push(format!("Printed at {}.", percent(smallest)));
        }
        let size = laid.choices.size.or(laid.own.size.as_ref().ok().copied());
        if !laid.choices.some {
            if size == Some(Size::Width) && laid.across > 1 {
                words.push(format!("The sheet is too wide for one page: it takes {} beside each other.", laid.across));
            } else if size == Some(Size::Page) && laid.of_one_sheet > 1 {
                words.push(format!("The sheet is too large for one page: it takes {}.", laid.of_one_sheet));
            }
        }
        if smallest < SMALL && size != Some(Size::Actual) {
            words.push(if laid.landscape {
                "The letters are very small. Actual size makes them larger, on more pages.".into()
            } else {
                "The letters are very small. Landscape or Actual size makes them larger.".into()
            });
        }
        (!words.is_empty()).then(|| words.join(" "))
    }
}

impl PrintSource for Source<'_> {
    fn settings(&mut self, ui: &mut Ui, look: &Look) {
        self.open.lay(self.session, self.choices);
        let Some(laid) = &self.open.laid else { return };
        let (own, c) = (&laid.own, &mut *self.choices);
        print_choice(
            ui,
            look,
            "What to print",
            &[(What::Sheet, "This sheet"), (What::Cells, "Selected cells"), (What::All, "All sheets")],
            &mut c.what,
        );
        match (c.what, own.area) {
            (What::Cells, _) => {
                let cells = self.open.cells.a1();
                print_note(
                    ui,
                    look,
                    &if self.open.more_blocks { format!("Only the last block you selected prints: {cells}.") } else { format!("Prints {cells}.") },
                );
            }
            (_, Some(area)) => {
                if !c.whole {
                    print_note(
                        ui,
                        look,
                        &area.map_or("Some sheets print only the cells their file names.".to_string(), |a| {
                            format!("Only {} prints, as the file says.", a.a1())
                        }),
                    );
                }
                print_tick(ui, look, if c.what == What::All { "Print the whole sheets" } else { "Print the whole sheet" }, &mut c.whole);
            }
            (_, None) => {}
        }
        let chosen = print_choice(ui, look, "Pages", &[(false, "All pages"), (true, "Some")], &mut c.some);
        if c.some {
            print_range(ui, look, &mut c.typed, chosen);
        }
        if laid.job.as_ref().is_ok_and(PrintJob::leaves_out) {
            print_note(ui, look, CUT);
        }
        let (paper, landscape) = (&mut c.paper, &mut c.landscape);
        print_pair(
            ui,
            |ui| field(ui, look, "Paper", &PAPERS, &own.paper, paper),
            |ui| field(ui, look, "Direction", &[(false, "Portrait"), (true, "Landscape")], &own.landscape, landscape),
        );
        let sizes = [(Size::Width, "Fit the width"), (Size::Page, "Fit on one page"), (Size::Actual, "Actual size")];
        field(ui, look, "Size", &sizes, &own.size, &mut c.size);
        if let Some(words) = Self::size_words(laid) {
            print_note(ui, look, &words);
        }
        field(ui, look, "Margins", &Margins::ALL, &own.margins, &mut c.margins);
        let frozen = own.frozen.map(|n| format!("Frozen {}", rows(1, n)));
        let mut repeats = vec![(Repeat::Nothing, "Nothing")];
        if let Some(words) = &frozen {
            repeats.push((Repeat::Frozen, words));
        } else if c.repeat == Some(Repeat::Frozen) {
            // The sheet chosen for had frozen rows, this one has none.
            c.repeat = None;
        }
        if own.frozen != Some(1) {
            repeats.push((Repeat::First, "First row"));
        } else if c.repeat == Some(Repeat::First) {
            c.repeat = Some(Repeat::Frozen);
        }
        field(ui, look, "Repeat at the top of every page", &repeats, &own.repeat, &mut c.repeat);
        tick(ui, look, "Lines between cells", &own.gridlines, &mut c.gridlines);
        tick(ui, look, "Row numbers and column letters", &own.headings, &mut c.headings);
        print_note(
            ui,
            look,
            if c.what == What::All { "Hidden sheets, rows and columns are left out." } else { "Hidden rows and columns are left out." },
        );
    }

    fn pages(&mut self) -> Result<usize, String> {
        if self.open.fonts.on {
            return Err(PREPARING.into());
        }
        self.open.lay(self.session, self.choices);
        match self.open.laid.as_ref().map(|l| &l.job) {
            Some(Ok(job)) => Ok(job.page_count()),
            Some(Err(why)) => Err(why.clone()),
            None => Err(FAILED.into()),
        }
    }

    fn size(&mut self, page: usize) -> Vec2 {
        let job = self.open.laid.as_ref().and_then(|l| l.job.as_ref().ok());
        job.and_then(|j| j.page_size(page)).map_or(Vec2::splat(1.0), |(w, h)| vec2(w, h))
    }

    fn picture(&mut self, _ctx: &egui::Context, _page: usize, _scale: f32) -> Option<TextureId> {
        None
    }

    fn paint(&mut self, painter: &egui::Painter, page: usize, at: egui::Rect) {
        let open = &mut *self.open;
        if open.preview.as_ref().is_none_or(|p| p.0 != page) {
            let Some(Ok(job)) = open.laid.as_mut().map(|l| &mut l.job) else { return };
            open.preview = job.page(&open.wb, page).map(|p| (page, PagePreview::new(p)));
            open.drawn += 1;
        }
        if let Some((_, preview)) = &mut open.preview {
            preview.paint(painter, at);
        }
    }

    fn changed(&self) -> Option<&'static str> {
        self.open.changed.then_some("spreadsheet")
    }
}

/// How a sheet starts whose file says nothing of printing: as wide as the paper, on the paper of this place.
/// For the print screen and Download as PDF alike.
pub(crate) fn start_with(app: &mut SheetApp) {
    let paper = if starbase_design::paper_region::letter_here() { "Letter" } else { "A4" };
    app.session.print_defaults = PrintDefaults { paper: Some(paper.into()), fit_width: true };
}

/// Ctrl+P, File › Print and the toolbar: asks for the screen.
pub(crate) fn ask(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(REQUEST), true));
    // The sheet gets no more keys from now on.
    crate::input::note_modal(ctx);
    ctx.request_repaint();
}

/// Whether the screen was asked for, for a test with a part of the page.
#[cfg(test)]
pub(crate) fn take_asked(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique(REQUEST))).is_some()
}

/// The print screen of the window, and what was chosen in it last.
#[derive(Default)]
pub(crate) struct Print {
    open: Option<Open>,
    /// Asked for, and the box that had the keys has let go of them: it may write on losing them, so the
    /// spreadsheet that is printed is taken after that.
    coming: bool,
    choices: Choices,
    /// The spreadsheet the choices are for, and the sheet the pages and cells are for.
    of: Option<(String, usize)>,
}

impl Print {
    pub(crate) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    fn is_asked(&self, ctx: &egui::Context) -> bool {
        self.coming || ctx.data(|d| d.get_temp::<bool>(egui::Id::unique(REQUEST))).is_some()
    }

    /// Each frame, before the sheet is drawn: one step towards the open screen. `file`: the spreadsheet's id on
    /// the server; the choices of another one don't count.
    pub(crate) fn come(&mut self, app: &mut SheetApp, ctx: &egui::Context, file: Option<String>) {
        let asked = ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique(REQUEST))).is_some();
        if std::mem::take(&mut self.coming) {
            // A window that opened in between has the person's eye; what it asks may matter to the print.
            if app.message.is_none() && app.dialog.is_none() && ctx.memory(|m| m.top_modal_layer()).is_none() {
                self.open_now(app, file);
            }
        } else if asked && self.open.is_none() {
            self.coming = true;
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            crate::input::note_modal(ctx);
            ctx.request_repaint();
        }
    }

    fn open_now(&mut self, app: &mut SheetApp, file: Option<String>) {
        start_with(app);
        let Some(open) = Open::new(app, file) else { return };
        self.choices_for(&open);
        self.open = Some(open);
    }

    /// Another spreadsheet starts anew. On another sheet of it the pages that were chosen are others.
    fn choices_for(&mut self, open: &Open) {
        let of = (open.file.clone().unwrap_or_else(|| open.uid.to_string()), open.wb.active_sheet());
        match &self.of {
            Some(before) if before.0 != of.0 => self.choices = Choices::default(),
            Some(before) if before.1 != of.1 => {
                (self.choices.what, self.choices.some, self.choices.typed) = Default::default();
            }
            _ => {}
        }
        self.of = Some(of);
    }

    pub(crate) fn close(&mut self) {
        (self.open, self.coming) = (None, false);
    }

    /// Before the frame: Ctrl+O would put another file under the open screen. Every other key is the screen's:
    /// nothing else is drawn while it is there, and on its way `ask` makes the sheet deaf.
    pub(crate) fn keep_from_the_sheet(&self, events: &mut Vec<egui::Event>) {
        if self.is_open() {
            events.retain(|e| !matches!(e, egui::Event::Key { key: egui::Key::O, pressed: true, modifiers, .. } if modifiers.command));
        }
    }

    /// A file dropped on the print screen goes nowhere, and that is said. True: it was refused.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "files are dropped on a browser page"))]
    pub(crate) fn refuses_drop(&self, ctx: &egui::Context) -> bool {
        let refuse = self.open.is_some() || self.is_asked(ctx);
        if refuse {
            message_bar::say(ctx, OWNER, NOT_ADDED, None);
        }
        refuse
    }

    /// Draws the screen while it is open.
    pub(crate) fn ui(&mut self, app: &mut SheetApp, ctx: &egui::Context, dark: bool, file: Option<String>, fonts: &WebFonts) {
        let Some(open) = &mut self.open else { return };
        let Some(d) = app.session.active().filter(|d| d.uid == open.uid || (file.is_some() && file == open.file)) else {
            return self.close();
        };
        open.changed = !Arc::ptr_eq(&d.wb, &open.copied_from);
        open.look_for_fonts(ctx, fonts);
        let mut screen = std::mem::take(&mut open.screen);
        let act = screen.show(ctx, dark, crate::icons::icon_in, &mut Source { open, choices: &mut self.choices, session: &app.session });
        for (name, rect) in screen.rects() {
            crate::house::target(ctx, name, *rect);
        }
        open.screen = screen;
        match act {
            None => {}
            Some(PrintAct::Back) => self.close(),
            Some(PrintAct::Refresh) => {
                let screen = std::mem::take(&mut open.screen);
                if let Some(mut new) = Open::new(app, file) {
                    // The same place in the same screen, with the cells as they are now.
                    new.screen = screen;
                    self.choices_for(&new);
                    self.open = Some(new);
                }
            }
            Some(act @ (PrintAct::Print | PrintAct::Save)) => {
                let print = act == PrintAct::Print;
                let said = match hand_over(open, app, &self.choices, print) {
                    Ok(letters) => {
                        let words = [letters, fonts.printed_without(app, &SheetApp::fonts_of(&open.wb), ctx, print)];
                        Some(words.into_iter().flatten().collect::<Vec<_>>().join(" ")).filter(|w| !w.is_empty()).map(|w| (BAR, w))
                    }
                    Err(e) => {
                        log::error!("print: {e}");
                        Some((OWNER, if print { FAILED } else { NOT_SAVED }.to_string()))
                    }
                };
                if let Some((owner, words)) = said {
                    message_bar::say(ctx, owner, &words, None);
                }
            }
        }
    }

    /// For the test hook.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's test hook"))]
    pub(crate) fn state(&self) -> Value {
        let Some(open) = &self.open else { return Value::Null };
        let job = open.laid.as_ref().map(|l| &l.job);
        json!({
            "page": open.screen.page() + 1,
            "pages": job.and_then(|j| j.as_ref().ok()).map(PrintJob::page_count),
            "why": job.and_then(|j| j.as_ref().err()),
            "waiting": open.fonts.on,
            "making": open.screen.is_making(),
            "changed": open.changed,
            "drawn": open.drawn,
            "scale": open.laid.as_ref().map(|l| [l.scale.0, l.scale.1]),
            "words": open.laid.as_ref().and_then(Source::size_words),
            "choices": format!("{:?}", self.choices),
        })
    }
}

/// Makes the PDF, and gives it to the browser's print window or saves it. What to say of letters it had no room for.
fn hand_over(open: &mut Open, app: &SheetApp, choices: &Choices, print: bool) -> Result<Option<String>, String> {
    open.lay(&app.session, choices);
    let params = open.laid.as_ref().map(|l| l.params.clone()).unwrap_or_default();
    let mut job = open.job(&app.session, choices, &params)?;
    let (bytes, _) = job.pdf(&open.wb);
    if print {
        app.services.print.as_ref().ok_or("printing is unavailable here")?(&bytes);
    } else {
        let name = format!("{}.pdf", gridcraft_engine::io::title_stem(&open.title));
        app.services.download.as_ref().ok_or("downloads are unavailable here")?(&name, &bytes);
    }
    let n = job.letters_left_out();
    Ok((n > 0).then(|| format!("There are more different Chinese, Japanese or other special characters here than one PDF or print can hold. Characters shown as an empty box: {n}.")))
}
