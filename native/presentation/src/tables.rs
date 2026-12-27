use gpui::{prelude::*, *};
use gpui_component::{
    Sizable, Size,
    table::{Column, Table, TableDelegate, TableState},
};
use std::rc::Rc;

pub struct Cell {
    text: String,
    color: u32,
    hint: Option<String>,
    actions: Vec<Action>,
    open_row: Option<Click>,
}
type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
struct Action(&'static str, &'static str, Click);

impl Cell {
    pub fn number(value: Option<f64>) -> Self {
        Self::new(value.map_or_else(|| "—".into(), |v| format!("{v:.1}")))
    }
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            color: 0xe4e4e4,
            actions: vec![],
            open_row: None,
            hint: None,
        }
    }
    pub fn on_row_click(
        mut self,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.open_row = Some(Rc::new(click));
        self
    }
    pub fn hint(mut self, text: &str) -> Self {
        self.hint = Some(text.to_owned());
        self
    }
    pub fn color(mut self, color: u32) -> Self {
        self.color = color;
        self
    }
    pub fn action(
        mut self,
        icon: &'static str,
        tip: &'static str,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.actions.push(Action(icon, tip, Rc::new(click)));
        self
    }
}
struct Data {
    columns: Vec<Column>,
    rows: Vec<Vec<Cell>>,
}
impl TableDelegate for Data {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }
    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }
    fn column(&self, col: usize, _: &App) -> &Column {
        &self.columns[col]
    }
    fn render_tr(
        &mut self,
        row: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        let open = self
            .rows
            .get(row)
            .and_then(|cells| cells.iter().find_map(|cell| cell.open_row.clone()));
        div().id(("row", row)).when_some(open, |d, open| {
            d.cursor_pointer()
                .on_click(move |event, window, cx| open(event, window, cx))
        })
    }
    fn render_th(
        &mut self,
        col: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
            .w_full()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .when(col > 0, |d| d.text_right())
            .child(self.columns[col].name.clone())
    }
    fn render_td(
        &mut self,
        row: usize,
        col: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let cell = &self.rows[row][col];
        let text = cell.text.clone();
        let label = div()
            .id(("value", col))
            .w_full()
            .truncate()
            .text_sm()
            .text_color(rgb(cell.color))
            .when(col > 0, |d| d.text_right())
            .child(text.clone());
        if cell.actions.is_empty() {
            return label
                .when(col == 0, |d| {
                    let text = cell.hint.clone().unwrap_or(text);
                    d.tooltip(crate::controls::tip(text))
                })
                .into_any_element();
        }
        div()
            .flex()
            .size_full()
            .items_center()
            .justify_end()
            .gap_1()
            .when(!text.is_empty(), |d| d.child(label))
            .children(cell.actions.iter().map(|Action(icon, tip, click)| {
                let click = click.clone();
                div()
                    .id(*icon)
                    .flex_none()
                    .size(px(26.))
                    .rounded_md()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(0x393939)))
                    .tooltip(crate::controls::tip(*tip))
                    .child(
                        svg()
                            .path(*icon)
                            .size_4()
                            .text_color(rgb(if *icon == "trash" { 0xff9689 } else { 0xdadada })),
                    )
                    .on_click(move |e, w, cx| {
                        cx.stop_propagation();
                        click(e, w, cx)
                    })
            }))
            .into_any_element()
    }
    fn render_last_empty_col(
        &mut self,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
    }
}

#[derive(IntoElement)]
pub struct Grid {
    id: &'static str,
    headers: Vec<(&'static str, f32)>,
    rows: Vec<Vec<Cell>>,
}
impl Grid {
    pub fn new<const N: usize>(
        id: &'static str,
        headers: [(&'static str, f32); N],
        rows: impl IntoIterator<Item = [Cell; N]>,
    ) -> Self {
        Self {
            id,
            headers: headers.into(),
            rows: rows.into_iter().map(Vec::from).collect(),
        }
    }
}
impl RenderOnce for Grid {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let size = Size::Large;
        let height = size.table_row_height() * (1 + self.rows.len().min(9)) as f32;
        let minimum = self.headers[0].1;
        let fixed = self.headers.iter().skip(1).map(|h| h.1).sum::<f32>();
        let state = window.use_keyed_state(self.id, cx, |window, cx| {
            let columns = self
                .headers
                .iter()
                .map(|&(name, width)| {
                    Column::new(name, name)
                        .width(px(width))
                        .movable(false)
                        .resizable(false)
                })
                .collect();
            TableState::new(
                Data {
                    columns,
                    rows: Vec::new(),
                },
                window,
                cx,
            )
            .row_selectable(false)
            .col_selectable(false)
        });
        state.update(cx, |s, cx| {
            let data = s.delegate_mut();
            let changed = data.rows.len() != self.rows.len()
                || data.columns[0].name.as_ref() != self.headers[0].0;
            data.rows = self.rows;
            if changed {
                data.columns[0].name = self.headers[0].0.into();
                s.refresh(cx);
            }
        });
        div()
            .id(self.id)
            .relative()
            .w_full()
            .h(height)
            .flex_none()
            .rounded_md()
            .overflow_hidden()
            .child(
                div().absolute().inset_0().child(
                    Table::new(&state)
                        .with_size(size)
                        .bordered(false)
                        .stripe(false),
                ),
            )
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let width = (bounds.size.width - px(fixed)).max(px(minimum));
                        if state.read(cx).delegate().columns[0].width != width {
                            cx.defer(move |cx| {
                                state.update(cx, |s, cx| {
                                    s.delegate_mut().columns[0].width = width;
                                    s.refresh(cx);
                                })
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
    }
}
