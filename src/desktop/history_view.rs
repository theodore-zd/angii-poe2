use super::{History, shortcut_help::ShortcutHelp};
use angii::{
    ledger::Entry,
    market::{MarketHour, previous_hour},
};
use gpui::{
    ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, rgb,
};

const BACKGROUND: u32 = 0x121619;
const SURFACE: u32 = 0x1b2227;
const HOVER: u32 = 0x252f35;
const TEXT: u32 = 0xe8eeeb;
const MUTED: u32 = 0xa9b8bd;
const MINT: u32 = 0x9be4c1;
const BORDER: u32 = 0x303a40;

impl Render for History {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = match self.rows.len() {
            1 => "1 saved trade".to_owned(),
            n if self.has_older => format!("Showing the latest {n} saved trades"),
            n => format!("{n} saved trades"),
        };
        let rows = self.rows.iter().map(|entry| self.trade_row(entry, cx));
        let history = div()
            .id("history-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_3()
            .pb_3()
            .children(rows)
            .when(
                self.rows.is_empty() && self.history_error.is_none(),
                |list| {
                    list.child(
                        div()
                            .rounded_lg()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .bg(rgb(SURFACE))
                            .p_3()
                            .text_sm()
                            .child("No saved trades"),
                    )
                },
            )
            .when(self.has_older, |list| {
                list.child(div().mt_2().child(button(
                    "older",
                    "Show older trades",
                    cx,
                    |view, _| {
                        view.history_limit += 50;
                        view.refresh();
                    },
                )))
            });

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BACKGROUND))
            .text_color(rgb(TEXT))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::local_key))
            .child(
                div()
                    .px_3()
                    .py_2()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Trade history"),
                    )
                    .child(div().flex_1().text_sm().text_color(rgb(MUTED)).child(count))
                    .child(button(
                        "capture-details",
                        if self.details_open {
                            "Close tools"
                        } else {
                            "Tools"
                        },
                        cx,
                        |view, _| {
                            view.details_open = !view.details_open;
                        },
                    )),
            )
            .when_some(self.history_error.clone(), |root, error| {
                root.child(
                    div()
                        .px_5()
                        .pb_3()
                        .text_sm()
                        .text_color(rgb(0xf3be9e))
                        .child(error),
                )
            })
            .when(self.details_open, |root| root.child(self.capture_tools(cx)))
            .when(!self.rows.is_empty(), |root| {
                root.child(
                    div().mx_3().child(
                        table_line("Captured", "Spent", "Received", "Recv. / spent", "")
                            .bg(rgb(SURFACE))
                            .text_color(rgb(MUTED)),
                    ),
                )
            })
            .child(history)
    }
}

impl History {
    fn capture_tools(&self, cx: &mut Context<Self>) -> Div {
        div()
            .mx_3()
            .mb_2()
            .p_3()
            .rounded_lg()
            .bg(rgb(SURFACE))
            .text_sm()
            .child(self.status.clone())
            .child(
                div()
                    .mt_2()
                    .text_color(rgb(MUTED))
                    .child(self.shortcuts.message.clone()),
            )
            .child(
                div()
                    .mt_1()
                    .text_color(rgb(MUTED))
                    .child(self.log_status.clone()),
            )
            .when(self.registrations > 0, |panel| {
                panel.child(div().mt_1().text_color(rgb(MUTED)).child(format!(
                    "Orders registered this session: {}",
                    self.registrations
                )))
            })
            .child(
                div()
                    .mt_3()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(button(
                        "capture",
                        if self.capturing {
                            "Capturing…"
                        } else {
                            "Capture now"
                        },
                        cx,
                        |view, cx| view.capture(cx),
                    ))
                    .child(button(
                        "overlay",
                        if self.overlay_enabled {
                            "Overlay on"
                        } else {
                            "Overlay off"
                        },
                        cx,
                        |view, cx| view.toggle_overlay(cx),
                    ))
                    .child(button("help", "Shortcut setup", cx, |view, _| {
                        view.shortcut_help = if view.shortcut_help.is_none() {
                            Some(ShortcutHelp::new())
                        } else {
                            None
                        };
                    })),
            )
            .when_some(self.shortcut_help.as_ref(), |panel, help| {
                panel.child(help.render(cx))
            })
    }

    fn trade_row(&self, entry: &Entry, cx: &mut Context<Self>) -> Div {
        let id = entry.id;
        let expanded = self.selected_trade == Some(id);
        let trade = &entry.trade;
        div()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                table_line(
                    local_time(entry.captured_at),
                    format!("{} {}", trade.spent_amount, trade.spent),
                    format!("{} {}", trade.received_amount, trade.received),
                    trade.rate().map_or_else(|| "—".into(), format_rate),
                    if expanded { "−" } else { "+" },
                )
                .id(("trade", id as usize))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(HOVER)))
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.focus.focus(window, cx);
                    view.selected_trade = (view.selected_trade != Some(id)).then_some(id);
                    cx.notify();
                })),
            )
            .when(expanded, |row| row.child(self.trade_details(entry, cx)))
    }

    fn trade_details(&self, entry: &Entry, cx: &mut Context<Self>) -> Div {
        let trade = &entry.trade;
        let hour = previous_hour(entry.captured_at);
        let panel = div().px_2().py_2().bg(rgb(SURFACE)).text_sm().flex().flex_col().gap_1()
            .when_some(entry.offered_amount.filter(|&offered| offered >= trade.spent_amount && trade.spent_amount > 0), |panel, offered| {
                    let returned = offered - trade.spent_amount;
                    let improvement = 100. * f64::from(returned) / f64::from(trade.spent_amount);
                    panel.child(format!(
                        "Offered {offered} {} · {returned} returned · {improvement:+.1}% vs posted rate",
                        trade.spent
                    ))
            })
            .child(div().text_color(rgb(MUTED)).child("Fill time: —"));
        if !MarketHour::supports(trade) {
            return panel.child("Market data unavailable for this pair");
        }
        if let Some(data) = self.markets.get(&hour) {
            return match data.compare(trade) {
                Ok(quotes) if !quotes.is_empty() => panel
                    .child(format!("Market · {} local · Before fees", local_time(hour)))
                    .children(quotes.into_iter().map(|quote| {
                        div()
                            .px_2()
                            .py_1()
                            .bg(rgb(BACKGROUND))
                            .flex()
                            .flex_wrap()
                            .gap_3()
                            .child(div().flex_1().child(quote.league))
                            .child(format!("{} benchmark", format_rate(quote.rate)))
                            .child(format!("{:+.1}% vs benchmark", quote.difference_percent))
                            .child(
                                div()
                                    .text_color(rgb(MUTED))
                                    .child(format!("{} traded", quote.spent_volume)),
                            )
                    })),
                Ok(_) => panel.child("No reported trades for this pair in that hour."),
                Err(error) => panel.child(error.to_string()),
            };
        }
        if self.market_loading == Some(hour) {
            return panel.child("Loading market data…");
        }
        let error = self
            .market_error
            .as_ref()
            .filter(|(failed, _)| *failed == hour);
        panel
            .when_some(error, |panel, (_, message)| panel.child(message.clone()))
            .child(button(
                "load-market",
                if error.is_some() {
                    "Retry market comparison"
                } else {
                    "Load market comparison"
                },
                cx,
                move |view, cx| {
                    view.load_market(hour, cx);
                },
            ))
    }

    fn load_market(&mut self, hour: i64, cx: &mut Context<Self>) {
        if self.market_loading.is_some() {
            return;
        }
        self.market_loading = Some(hour);
        self.market_error = None;
        let request = cx
            .background_executor()
            .spawn(async move { MarketHour::fetch(hour) });
        cx.spawn(async move |view, cx| {
            let result = request.await;
            _ = view.update(cx, |view, cx| {
                view.market_loading = None;
                match result {
                    Ok(data) => {
                        if view.markets.len() >= 4 {
                            view.markets.pop_first();
                        }
                        view.markets.insert(hour, data);
                    }
                    Err(error) => view.market_error = Some((hour, format!("{error:#}"))),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn button(
    id: &'static str,
    label: &'static str,
    cx: &mut Context<History>,
    action: impl Fn(&mut History, &mut Context<History>) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(SURFACE))
        .hover(|style| style.bg(rgb(HOVER)))
        .text_sm()
        .cursor_pointer()
        .child(label)
        .on_click(cx.listener(move |view, _: &ClickEvent, window, cx| {
            view.focus.focus(window, cx);
            action(view, cx);
            cx.notify();
        }))
}

fn table_line(
    captured: impl Into<gpui::SharedString>,
    spent: impl Into<gpui::SharedString>,
    received: impl Into<gpui::SharedString>,
    rate: impl Into<gpui::SharedString>,
    disclosure: &'static str,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .text_sm()
        .child(
            div()
                .w(px(130.))
                .flex_shrink_0()
                .text_color(rgb(MUTED))
                .child(captured.into()),
        )
        .child(div().flex_1().min_w_0().child(spent.into()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(rgb(MINT))
                .child(received.into()),
        )
        .child(
            div()
                .w(px(88.))
                .flex_shrink_0()
                .text_right()
                .child(rate.into()),
        )
        .child(
            div()
                .w(px(12.))
                .flex_shrink_0()
                .text_color(rgb(MUTED))
                .child(disclosure),
        )
}

fn local_time(timestamp: i64) -> String {
    jiff::Timestamp::from_second(timestamp)
        .map(|time| {
            time.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| "Time unavailable".into())
}

fn format_rate(rate: f64) -> String {
    if rate < 0.0001 {
        format!("{rate:.2e}")
    } else {
        format!("{rate:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .into()
    }
}
