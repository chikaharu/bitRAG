 self.styles.total_rx_style,
                    )))
                    .block(Block::default()),
                    col2_loc[2],
                );
                f.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        avg_tx_packet_size_label,
                        self.styles.total_tx_style,
                    )))
                    .block(Block::default()),
                    col2_loc[3],
                );
            } else {
                // Horizontal 4-column layout
                let constraints = [
                    Constraint::Percentage(25),
                    Constraint::Percentage(25),
                    Constraint::Percentage(25),
                    Constraint::Percentage(25),
                ];

                let divided_loc = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints(constraints)
                    .split(draw_loc);

                // Column 1: RX/TX
                let col1_loc = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Percentage(100)])
                    .horizontal_margin(1)
                    .split(divided_loc[0]);
                let col1_text = vec![
                    Line::from(Span::styled(rx_label, self.styles.rx_style)),
                    Line::from(Span::styled(tx_label, self.styles.tx_style)),
                ];
                f.render_widget(
                    Paragraph::new(col1_text).block(Block::default()),
                    col1_loc[0],
                );

                // Column 2: Total RX/TX
                let col2_loc = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Percentage(100)])
                    .horizontal_margin(1)
                    .split(divided_loc[1]);
                let col2_text = vec![
                    Line::from(Span::styled(total_rx_label, self.styles.total_rx_style)),
                    Line::from(Span::styled(total_tx_label, self.styles.total_tx_style)),
                ];
                f.render_widget(
                    Paragraph::new(col2_text).block(Block::default()),
                    col2_loc[0],
                );

                // Column 3: RX/TX packets
                let col3_loc = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Percentage(100)])
                    .horizontal_margin(1)
                    .split(divided_loc[2]);
                let col3_text = vec![
                    Line::from(Span::styled(rx_packet_rate_label, self.styles.rx_style)),
                    Line::from(Span::styled(tx_packet_rate_label, self.styles.tx_style)),
                ];
                f.render_widget(
                    Paragraph::new(col3_text).block(Block::default()),
                    col3_loc[0],
                );

                // Column 4: AVG RX/TX packets
                let col4_loc = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Percentage(100)])
                    .horizontal_margin(1)
                    .split(divided_loc[3]);
                let col4_text = vec![
                    Line::from(Span::styled(
                        avg_rx_packet_size_label,
                        self.styles.total_rx_style,
                    )),
                    Line::from(Span::styled(
                        avg_tx_packet_size_label,
                        self.styles.total_tx_style,
                    )),
                ];
                f.render_widget(
                    Paragraph::new(col4_text).block(Block::default()),
                    col4_loc[0],
                );
            }
        } else {
            // No packets, 2-column layout
            let constraints = [Constraint::Percentage(50), Constraint::Percentage(50)];

            let divided_loc = Layout::default()
                .direction(Direction::Horizontal)
                .constraints(constraints)
                .split(draw_loc);

            // Column 1: RX/TX
            let col1_loc = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(100)])
                .horizontal_margin(1)
                .split(divided_loc[0]);
            let col1_text = vec![
                Line::from(Span::styled(rx_label, self.styles.rx_style)),
                Line::from(Span::styled(tx_label, self.styles.tx_style)),
            ];
            f.render_widget(
                Paragraph::new(col1_text).block(Block::default()),
                col1_loc[0],
            );

            // Column 2: Total RX/TX
            let col2_loc = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(100)])
                .horizontal_margin(1)
                .split(divided_loc[1]);
            let col2_text = vec![
                Line::from(Span::styled(total_rx_label, self.styles.total_rx_style)),
                Line::from(Span::styled(total_tx_label, self.styles.total_tx_style)),
            ];
            f.render_widget(
                Paragraph::new(col2_text).block(Block::default()),
                col2_loc[0],
            );
        }

        // Update draw loc in widget map
        if app_state.should_get_widget_bounds() {
            if let Some(widget) = app_state.widget_map.get_mut(&widget_id) {
                widget.top_left_corner = Some((draw_loc.x, draw_loc.y));
                widget.bottom_right_corner =
                    Some((draw_loc.x + draw_loc.width, draw_loc.y + draw_loc.height));
            }
        }
    }
}

use std::time::Duration;

use tui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    symbols::Marker,
    text::Text,
    widgets::{Row, Table},
};

use crate::{
    app::{App, AppConfigFields, AxisScaling},
    canvas::{
        Painter,
        components::time_graph::{
            AxisBound, ChartScaling, GraphData, LegendConstraints, TimeGraph,
        },
        drawing_utils::{should_hide_x_label, widget_block},
        widgets::{PacketInfo, calculate_packet_info},
    },
    utils::{
        data_units::*,
        general::{saturating_log2, saturating_log10},
    },
    widgets::{NetWidgetHeightCache, NetWidgetState},
};

impl Painter {
    pub fn draw_network(
        &self, f: &mut Frame<'_>, app_state: &mut App, draw_loc: Rect, widget_id: u64,
    ) {
        if app_state.app_config_fields.use_old_network_legend {
            const LEGEND_HEIGHT: u16 = 4;
            let network_chunk = Layout::default()
                .direction(Direction::Vertical)
                .margin(0)
                .constraints([
                    Constraint::Length(draw_loc.height.saturating_sub(LEGEND_HEIGHT)),
                    Constraint::Length(LEGEND_HEIGHT),
                ])
                .split(draw_loc);

            self.draw_network_graph(f, app_state, network_chunk[0], widget_id);
            self.draw_old_network_labels(f, app_state, network_chunk[1], widget_id);
        } else {
            self.draw_network_graph(f, app_state, draw_loc, widget_id);
        }

        if app_state.should_get_widget_bounds() {
            // Update draw loc in widget map
            // Note that in both cases, we always go to the same widget id so it's fine to
            // do it like this lol.
            if let Some(network_widget) = app_state.widget_map.get_mut(&widget_id) {
                network_widget.top_left_corner = Some((draw_loc.x, draw_loc.y));
                network_widget.bottom_right_corner =
                    Some((draw_loc.x + draw_loc.width, draw_loc.y + draw_loc.height));
            }
        }
    }

    pub fn draw_network_graph(
        &self, f: &mut Frame<'_>, app_state: &mut App, draw_loc: Rect, widget_id: u64,
    ) {
        if let Some(network_widget_state) =
            app_state.states.net_state.widget_states.get_mut(&widget_id)
        {
            let shared_data = app_state.data_store.get_data();
            let network_latest_data = &(shared_data.network_harvest);
            let rx_points = &(shared_data.timeseries_data.rx);
            let tx_points = &(shared_data.timeseries_data.tx);
            let times = &(shared_data.timeseries_data.time);
            let time_start = -(network_widget_state.current_display_time as f64);

            let border_style = self.get_border_style(widget_id, app_state.current_widget.widget_id);
            let hide_x_labels = should_hide_x_label(
                app_state.app_config_fields.hide_time,
                app_state.app_config_fields.autohide_time,
                &mut network_widget_state.autohide_timer,
                draw_loc,
            );

            let y_max = {
                if let Some(last_time) = times.last() {
                    let cached_network_height =
                        check_network_height_cache(network_widget_state, last_time);

                    let (mut biggest, mut biggest_time, oldest_to_check) = cached_network_height
                        .unwrap_or_else(|| {
                            let visible_duration =
                                Duration::from_millis(network_widget_state.current_display_time);

                            let visible_left_bound = match last_time.checked_sub(visible_duration) {
                                Some(v) => v,
                                None => {
                                    // On some systems (like Windows) it can be possible that the
                                    // current display time
                                    // causes subtraction to fail if, for example, the uptime of the
                                    // system is too low and current_display_time is too high. See https://github.com/ClementTsang/bottom/issues/1825.
                                    //
                                    // As such, we instead take the oldest visible time. This is a
                                    // bit inefficient, but
                                    // since it should only happen rarely, it should be fine.
                                    times
                                        .iter()
                                        .take_while(|t| {
                                            last_time.duration_since(**t) < visible_duration
                                        })
                                        .last()
                                        .cloned()
                                        .unwrap_or(*last_time)
                                }
                            };

                            (0.0, visible_left_bound, visible_left_bound)
                        });

                    for (&time, &v) in rx_points
                        .iter_along_base(times)
                        .rev()
                        .take_while(|&(&time, _)| time >= oldest_to_check)
                    {
                        if v > biggest {
                            biggest = v;
                            biggest_time = time;
                        }
                    }

                    for (&time, &v) in tx_points
                        .iter_along_base(times)
                        .rev()
                        .take_while(|&(&time, _)| time >= oldest_to_check)
                    {
                        if v > biggest {
                            biggest = v;
                            biggest_time = time;
                        }
                    }

                    network_widget_state.height_cache = Some(NetWidgetHeightCache {
                        best_point: (biggest_time, biggest),
                        right_edge: *last_time,
                        period: network_widget_state.current_display_time,
                    });

                    biggest
                } else {
                    0.0
                }
            };
            let (adjusted_y_max, y_labels) =
                adjust_network_data_point(y_max, &app_state.app_config_fields);
            let y_bounds = AxisBound::Max(adjusted_y_max);

            let use_old_network_legend = app_state.app_config_fields.use_old_network_legend;
            let legend_constraints = if use_old_network_legend {
                // Always hide it. Note that I could pass in `None` to the position as well but
                // eh this works.
                LegendConstraints {
                    width: Constraint::Length(0),
                    height: Constraint::Length(0),
                }
            } else {
                // Hide the legend if the width is 90% of the total widget width
                // or the height is greater than 75% of the total widget height.
                LegendConstraints {
                    width: Constraint::Ratio(9, 10),
                    height: Constraint::Ratio(3, 4),
                }
            };

            // TODO: Add support for clicking on legend to only show that value on chart.
            let use_binary_prefix = app_state.app_config_fields.network_use_binary_prefix;
            let unit_type = app_state.app_config_fields.network_unit_type;
            let unit = match unit_type {
                DataUnit::Byte => "B/s",
                DataUnit::Bit => "b/s",
            };

            let rx = get_unit_prefix(network_latest_data.rx, use_binary_prefix);
            let tx = get_unit_prefix(network_latest_data.tx, use_binary_prefix);
            let total_rx = convert_bits(network_latest_data.total_rx, use_binary_prefix);
            let total_tx = convert_bits(network_latest_data.total_tx, use_binary_prefix);

            let graph_data = if use_old_network_legend {
                let mut graph_data = vec![
                    GraphData::default()
                        .time(times)
                        .values(rx_points)
                        .style(self.styles.rx_style),
                    GraphData::default()
                        .time(times)
                        .values(tx_points)
                        .style(self.styles.tx_style),
                ];

                graph_data.extend(vec![
                    GraphData::default().style(self.styles.total_rx_style),
                    GraphData::default().style(self.styles.total_tx_style),
                ]);

                graph_data
            } else {
                let rx_label = format!("{:.1}{}{}", rx.0, rx.1, unit);
                let tx_label = format!("{:.1}{}{}", tx.0, tx.1, unit);
                let total_rx_label = format!("{:.1}{}", total_rx.0, total_rx.1);
                let total_tx_label = format!("{:.1}{}", total_tx.0, total_tx.1);

                // Add packets information if enabled and there's enough room.
                const MAX_LEGEND_WIDTH: u16 = 70;
                let approx_legend_width = draw_loc.width * 3 / 4;

                // FIXME: I'm not really a huge fan of this - I think it may be better to just
                // not support this and allow for more easily spawning a
                // separate legend table (basically old legend).
                if app_state.app_config_fields.network_show_packets
                    && approx_legend_width > MAX_LEGEND_WIDTH
                {
                    let PacketInfo {
                        rx_packet_rate,
                        tx_packet_rate,
                        avg_rx_packet_size,
                        avg_tx_packet_size,
                    } = calculate_packet_info(network_latest_data, use_binary_prefix);

                    let avg_rx_packet_size_label =
                        format!("{:.1}{}", avg_rx_packet_size.0, avg_rx_packet_size.1);
                    let avg_tx_packet_size_label =
                        format!("{:.1}{}", avg_tx_packet_size.0, avg_tx_packet_size.1);

                    vec![
                            GraphData::default()
                                .name(format!("RX: {rx_label:<10} All: {total_rx_label:<8} Packets: {rx_packet_rate:>8}pkt/s Avg: {avg_rx_packet_size_label}").into())
                                .time(times)
                                .values(rx_points)
                                .style(self.styles.rx_style),
                            GraphData::default()
                                .name(format!("TX: {tx_label:<10} All: {total_tx_label:<8} Packets: {tx_packet_rate:>8}pkt/s Avg: {avg_tx_packet_size_label}").into())
                                .time(times)
                                .values(tx_points)
                                .style(self.styles.tx_style),
                        ]
                } else {
                    vec![
                        GraphData::default()
                            .name(format!("RX: {rx_label:<10} All: {total_rx_label}").into())
                            .time(times)
                            .values(rx_points)
                            .style(self.styles.rx_style),
                        GraphData::default()
                            .name(format!("TX: {tx_label:<10} All: {total_tx_label}").into())
                            .time(times)
                            .values(tx_points)
                            .style(self.styles.tx_style),
                    ]
                }
            };

            let marker = if app_state.app_config_fields.use_dot {
                Marker::Dot
            } else {
                Marker::Braille
            };

            let scaling = match app_state.app_config_fields.network_scale_type {
                AxisScaling::Log => {
                    // TODO: I might change this behaviour later.
                    if app_state.app_config_fields.network_use_binary_prefix {
                        ChartScaling::Log2
                    } else {
                        ChartScaling::Log10
                    }
                }
                AxisScaling::Linear => ChartScaling::Linear,
            };

            TimeGraph {
                x_min: time_start,
                hide_x_labels,
                y_bounds,
                y_labels: &(y_labels.into_iter().map(Into::into).collect::<Vec<_>>()),
                graph_style: self.styles.graph_style,
                general_widget_style: self.styles.general_widget_style,
                border_style,
                border_type: self.styles.border_type,
                title: " Network ".into(),
                is_selected: app_state.current_widget.widget_id == widget_id,
                is_expanded: app_state.is_expanded,
                title_style: self.styles.widget_title_style,
                legend_position: app_state.app_config_fields.network_legend_position,
                legend_constraints: Some(legend_constraints),
                marker,
                scaling,
            }
            .draw(f, draw_loc, graph_data);
        }
    }

    fn draw_old_network_labels(
        &self, f: &mut Frame<'_>, app_state: &mut App, draw_loc: Rect, widget_id: u64,
    ) {
        let network_latest_data = &(app_state.data_store.get_data().network_harvest);
        let use_binary_prefix = app_state.app_config_fields.network_use_binary_prefix;
        let unit_type = app_state.app_config_fields.network_unit_type;
        let unit = match unit_type {
            DataUnit::Byte => "B/s",
            DataUnit::Bit => "b/s",
        };

        let rx = get_unit_prefix(network_latest_data.rx, use_binary_prefix);
        let tx = get_unit_prefix(network_latest_data.tx, use_binary_prefix);

        let rx_label = format!("{:.1}{}{}", rx.0, rx.1, unit);
        let tx_label = format!("{:.1}{}{}", tx.0, tx.1, unit);

        let total_rx = convert_bits(network_latest_data.total_rx, use_binary_prefix);
        let total_tx = convert_bits(network_latest_data.total_tx, use_binary_prefix);
        let total_rx_label = format!("{:.1}{}", total_rx.0, total_rx.1);
        let total_tx_label = format!("{:.1}{}", total_tx.0, total_tx.1);

        let total_network = if app_state.app_config_fields.network_show_packets {
            let PacketInfo {
                rx_packet_rate,
                tx_packet_rate,
                avg_rx_packet_size,
                avg_tx_packet_size,
            } = calculate_packet_info(network_latest_data, use_binary_prefix);

            let avg_rx_packet_size_label =
                format!("{:.1}{}", avg_rx_packet_size.0, avg_rx_packet_size.1);
            let avg_tx_packet_size_label =
                format!("{:.1}{}", avg_tx_packet_size.0, avg_tx_packet_size.1);

            vec![Row::new([
                Text::styled(rx_label, self.styles.rx_style),
                Text::styled(tx_label, self.styles.tx_style),
                Text::styled(total_rx_label, self.styles.total_rx_style),
                Text::styled(total_tx_label, self.styles.total_tx_style),
                Text::styled(format!("{rx_packet_rate}pkt/s"), self.styles.rx_style),
                Text::styled(format!("{tx_packet_rate}pkt/s"), self.styles.tx_style),
                Text::styled(avg_rx_packet_size_label, self.styles.rx_style),
                Text::styled(avg_tx_packet_size_label, self.styles.tx_style),
            ])]
        } else {
            vec![Row::new([
                Text::styled(rx_label, self.styles.rx_style),
                Text::styled(tx_label, self.styles.tx_style),
                Text::styled(total_rx_label, self.styles.total_rx_style),
                Text::styled(total_tx_label, self.styles.total_tx_style),
            ])]
        };

        let headers = if app_state.app_config_fields.network_show_packets {
            vec![
                "RX", "TX", "Total RX", "Total TX", "RX Pkts", "TX Pkts", "Avg RX", "Avg TX",
            ]
        } else {
            vec!["RX", "TX", "Total RX", "Total TX"]
        };
        let num_columns = headers.len();

        let column_width = draw_loc.width.saturating_sub(2) / num_columns as u16;

        // Draw
        let current_border_style = if app_state.current_widget.widget_id == widget_id {
            self.styles.highlighted_border_style
        } else {
            self.styles.border_style
        };
        let block = widget_block(
            app_state.app_config_fields.use_basic_mode,
            app_state.current_widget.widget_id == widget_id,
            self.styles.border_type,
            self.styles.general_widget_style,
        )
        .border_style(current_border_style);

        f.render_widget(
            Table::new(
                total_network,
                &((std::iter::repeat_n(column_width, num_columns))
                    .map(Constraint::Length)
                    .collect::<Vec<_>>()),
            )
            .header(Row::new(headers).style(self.styles.table_header_style))
            .block(block)
            .style(self.styles.text_style),
            draw_loc,
        );
    }
}

/// Returns a cached max value, it's time, and what period it covers if it is
/// cached.
#[inline]
fn check_network_height_cache(
    network_widget_state: &NetWidgetState, last_time: &std::time::Instant,
) -> Option<(f64, std::time::Instant, std::time::Instant)> {
    let visible_duration = Duration::from_millis(network_widget_state.current_display_time);

    if let Some(NetWidgetHeightCache {
        best_point,
        right_edge,
        period,
    }) = &network_widget_state.height_cache
    {
        if *period == network_widget_state.current_display_time
            && last_time.duration_since(best_point.0) < visible_duration
        {
            return Some((best_point.1, best_point.0, *right_edge));
        }
    }

    None
}

/// Returns the required labels.
///
/// TODO: This is _really_ ugly... also there might be a bug with certain
/// heights and too many labels. We may need to take draw height into account,
/// either here, or in the time graph itself.
fn adjust_network_data_point(max_entry: f64, config: &AppConfigFields) -> (f64, Vec<String>) {
    // So, we're going with an approach like this for linear data:
    // - Main goal is to maximize the amount of information displayed given a
    //   specific height. We don't want to drown out some data if the ranges are too
    //   far though!  Nor do we want to filter out too much data...
    // - Change the y-axis unit (kilo/kibi, mega/mebi...) dynamically based on max
    //   load.
    //
    // The idea is we take the top value, build our scale such that each "point" is
    // a scaled version of that. So for example, let's say I use 390 Mb/s.  If I
    // drew 4 segments, it would be 97.5, 195, 292.5, 390, and
    // probably something like 438.75?
    //
    // So, how do we do this in ratatui?  Well, if we are using intervals that tie
    // in perfectly to the max value we want... then it's actually not that
    // hard. Since ratatui accepts a vector as labels and will properly space
    // them all out... we just work with that and space it out properly.
    //
    // Dynamic chart idea based off of FreeNAS's chart design.
    //
    // ---
    //
    // For log data, we just use the old method of log intervals
    // (kilo/mega/giga/etc.). Keep it nice and simple.

    // Now just check the largest unit we correspond to... then proceed to build
    // some entries from there!

    let scale_type = config.network_scale_type;
    let use_binary_prefix = config.network_use_binary_prefix;
    let network_unit_type = config.network_unit_type;

    let unit_char = match network_unit_type {
        DataUnit::Byte => "B",
        DataUnit::Bit => "b",
    };

    match scale_type {
        AxisScaling::Linear => {
            let (k_limit, m_limit, g_limit, t_limit) = if use_binary_prefix {
                (
                    KIBI_LIMIT_F64,
                    MEBI_LIMIT_F64,
                    GIBI_LIMIT_F64,
                    TEBI_LIMIT_F64,
                )
            } else {
                (
                    KILO_LIMIT_F64,
                    MEGA_LIMIT_F64,
                    GIGA_LIMIT_F64,
                    TERA_LIMIT_F64,
                )
            };

            let max_entry_upper = if max_entry == 0.0 {
                // If it's 0, then just use a very low value so the labels aren't just "0.0" 4
                // times. This _also_ prevents the y-axis height range ever
                // being 0.
                1.0
            } else {
                max_entry * 1.5 // We use the bumped up version to calculate our unit type.
            };

            let (max_value_scaled, unit_prefix, unit_type): (f64, &str, &str) = {
                if max_entry_upper < k_limit {
                    (max_entry, "", unit_char)
                } else if max_entry_upper < m_limit {
                    (
                        max_entry / k_limit,
                        if use_binary_prefix { "Ki" } else { "K" },
                        unit_char,
                    )
                } else if max_entry_upper < g_limit {
                    (
                        max_entry / m_limit,
                        if use_binary_prefix { "Mi" } else { "M" },
                        unit_char,
                    )
                } else if max_entry_upper < t_limit {
                    (
                        max_entry / g_limit,
                        if use_binary_prefix { "Gi" } else { "G" },
                        unit_char,
                    )
                } else {
                    (
                        max_entry / t_limit,
                        if use_binary_prefix { "Ti" } else { "T" },
                        unit_char,
                    )
                }
            };

            // Finally, build an acceptable range starting from there, using the given
            // height! Note we try to put more of a weight on the bottom section
            // vs. the top, since the top has less data.
            let base_unit = max_value_scaled;
            let labels: Vec<String> = vec![
                format!("0{unit_prefix}{unit_type}"),
                format!("{:.1}", base_unit * 0.5),
                format!("{:.1}", base_unit),
                format!("{:.1}", base_unit * 1.5),
            ]
            .into_iter()
            .map(|s| {
                // Pull 5 as the longest legend value is generally going to be 5 digits (if they
                // somehow hit over 5 terabits per second)
                format!("{s:>5}")
            })
            .collect();

            (max_entry_upper, labels)
        }
        AxisScaling::Log => {
            let (m_limit, g_limit, t_limit) = if use_binary_prefix {
                (LOG_MEBI_LIMIT, LOG_GIBI_LIMIT, LOG_TEBI_LIMIT)
            } else {
                (LOG_MEGA_LIMIT, LOG_GIGA_LIMIT, LOG_TERA_LIMIT)
            };

            // Remember to do saturating log checks as otherwise 0.0 becomes inf, and you
            // get gaps!
            let max_entry = if use_binary_prefix {
                saturating_log2(max_entry)
            } else {
                saturating_log10(max_entry)
            };

            fn get_zero(network_use_binary_prefix: bool, unit_char: &str) -> String {
                format!(
                    "{}0{}",
                    if network_use_binary_prefix { "  " } else { " " },
                    unit_char
                )
            }

            fn get_k(network_use_binary_prefix: bool, unit_char: &str) -> String {
                format!(
                    "1{}{}",
                    if network_use_binary_prefix { "Ki" } else { "K" },
                    unit_char
                )
            }

            fn get_m(network_use_binary_prefix: bool, unit_char: &str) -> String {
                format!(
                    "1{}{}",
                    if network_use_binary_prefix { "Mi" } else { "M" },
                    unit_char
                )
            }

            fn get_g(network_use_binary_prefix: bool, unit_char: &str) -> String {
                format!(
                    "1{}{}",
                    if network_use_binary_prefix { "Gi" } else { "G" },
                    unit_char
                )
            }

            fn get_t(network_use_binary_prefix: bool, unit_char: &str) -> String {
                format!(
                    "1{}{}",
                    if network_use_binary_prefix { "Ti" } else { "T" },
                    unit_char
                )
            }

            fn get_p(network_use_binary_prefix: bool, unit_char: &str) -> String {
                format!(
                    "1{}{}",
                    if network_use_binary_prefix { "Pi" } else { "P" },
                    unit_char
                )
            }

            if max_entry < m_limit {
                (
                    m_limit,
                    vec![
                        get_zero(use_binary_prefix, unit_char),
                        get_k(use_binary_prefix, unit_char),
                        get_m(use_binary_prefix, unit_char),
                    ],
                )
            } else if max_entry < g_limit {
                (
                    g_limit,
                    vec![
                        get_zero(use_binary_prefix, unit_char),
                        get_k(use_binary_prefix, unit_char),
                        get_m(use_binary_prefix, unit_char),
                        get_g(use_binary_prefix, unit_char),
                    ],
                )
            } else if max_entry < t_limit {
                (
                    t_limit,
                    vec![
                        get_zero(use_binary_prefix, unit_char),
                        get_k(use_binary_prefix, unit_char),
                        get_m(use_binary_prefix, unit_char),
                        get_g(use_binary_prefix, unit_char),
                        get_t(use_binary_prefix, unit_char),
                    ],
                )
            } else {
                // I really doubt anyone's transferring beyond petabyte speeds...
                (
                    if use_binary_prefix {
                        LOG_PEBI_LIMIT
                    } else {
                        LOG_PETA_LIMIT
                    },
                    vec![
                        get_zero(use_binary_prefix, unit_char),
                        get_k(use_binary_prefix, unit_char),
                        get_m(use_binary_prefix, unit_char),
                        get_g(use_binary_prefix, unit_char),
                        get_t(use_binary_prefix, unit_char),
                        get_p(use_binary_prefix, unit_char),
                    ],
                )
            }
        }
    }
}

use tui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::{
    app::{App, AppSearchState},
    canvas::{
        Painter,
        components::data_table::{DrawInfo, SelectionState},
        drawing_utils::widget_block,
    },
};

const SORT_MENU_WIDTH: u16 = 7;

impl Painter {
    /// Draws and handles all process-related drawing.  Use this.
    /// - `widget_id` here represents the widget ID of the process widget
    ///   itself!
    pub fn draw_process(
        &self, f: &mut Frame<'_>, app_state: &mut App, draw_loc: Rect, widget_id: u64,
    ) {
        if let Some(proc_widget_state) = app_state.states.proc_state.widget_states.get(&widget_id) {
            let is_basic = app_state.app_config_fields.use_basic_mode;
            let search_height = if !is_basic { 5 } else { 3 };
            let is_sort_open = proc_widget_state.is_sort_open;

            let mut proc_draw_loc = draw_loc;
            if proc_widget_state.is_search_enabled() {
                let processes_chunk = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([Constraint::Min(0), Constraint::Length(search_height)])
                    .split(draw_loc);
                proc_draw_loc = processes_chunk[0];

                self.draw_search_field(f, app_state, processes_chunk[1], widget_id + 1);
            }

            if is_sort_open {
                let processes_chunk = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Length(SORT_MENU_WIDTH + 4), Constraint::Min(0)])
                    .split(proc_draw_loc);
                proc_draw_loc = processes_chunk[1];

                self.draw_sort_table(f, app_state, processes_chunk[0], widget_id + 2);
            }

            self.draw_processes_table(f, app_state, proc_draw_loc, widget_id);
        }

        if let Some(proc_widget_state) = app_state
            .states
            .proc_state
            .widget_states
            .get_mut(&widget_id)
        {
            // Reset redraw marker.
            if proc_widget_state.force_rerender {
                proc_widget_state.force_rerender = false;
            }
        }
    }

    /// Draws the process sort box.
    /// - `widget_id` represents the widget ID of the process widget itself.
    fn draw_processes_table(
        &self, f: &mut Frame<'_>, app_state: &mut App, draw_loc: Rect, widget_id: u64,
    ) {
        let should_get_widget_bounds = app_state.should_get_widget_bounds();
        if let Some(proc_widget_state) = app_state
            .states
            .proc_state
            .widget_states
            .get_mut(&widget_id)
        {
            let recalculate_column_widths =
                should_get_widget_bounds || proc_widget_state.force_rerender;

            let is_on_widget = widget_id == app_state.current_widget.widget_id;

            let draw_info = DrawInfo {
                loc: draw_loc,
                force_redraw: app_state.is_force_redraw,
                recalculate_column_widths,
                selection_state: SelectionState::new(app_state.is_expanded, is_on_widget),
            };

            proc_widget_state.table.draw(
                f,
                &draw_info,
                app_state.widget_map.get_mut(&widget_id),
                self,
            );
        }
    }

    /// Draws the process search field.
    /// - `widget_id` represents the widget ID of the search box itself --- NOT
    ///   the process widget state that is stored.
    fn draw_search_field(
        &self, f: &mut Frame<'_>, app_state: &mut App, draw_loc: Rect, widget_id: u64,
    ) {
        fn build_query_span(
            search_state: &AppSearchState, available_width: usize, is_on_widget: bool,
            currently_selected_text_style: Style, text_style: Style,
        ) -> Vec<Span<'_>> {
            let start_index = search_state.input_field_state.display_start_index();
            let cursor_index = search_state.input_field_state.cursor_index();
            let mut current_width = 0;
            let query = search_state.input_field_state.current_query();

            if is_on_widget {
                let mut res = Vec::with_capacity(available_width);

                for (index, grapheme, lengths) in
                    search_state.input_field_state.graphemes_with_ranges()
                {
                    if index < start_index {
                        continue;
                    } else if current_width > available_width {
                        break;
                    } else {
                        let styled = if index == cursor_index {
                            Span::styled(grapheme, currently_selected_text_style)
                        } else {
                            Span::styled(grapheme, text_style)
                        };

                        res.push(styled);
                        current_width += lengths.end - lengths.start;
                    }
                }

                if cursor_index == query.len() {
                    res.push(Span::styled(" ", currently_selected_text_style))
                }

                res
            } else {
                // This is easier - we just need to get a range of graphemes, rather than
                // dealing with possibly inserting a cursor (as none is shown!)
                vec![Span::styled(query.to_string(), text_style)]
            }
        }

        let is_basic = app_state.app_config_fields.use_basic_mode;

        if let Some(proc_widget_state) = app_state
            .states
            .proc_state
            .widget_states
            .get_mut(&(widget_id - 1))
        {
            let is_selected = widget_id == app_state.current_widget.widget_id;
            let num_columns = usize::from(draw_loc.width);
            const SEARCH_TITLE: &str = "> ";
            let offset = 4;
            let available_width = if num_columns > (offset + 3) {
                num_columns - offset
            } else {
                num_columns
            };

            proc_widget_state
                .proc_search
                .search_state
                .input_field_state
                .get_start_position(available_width, app_state.is_force_redraw);

            // TODO: [CURSOR] blinking cursor?
            let query_with_cursor = build_query_span(
                &proc_widget_state.proc_search.search_state,
                available_width,
                is_selected,
                self.styles.selected_text_style,
                self.styles.text_style,
            );

            let mut search_text = vec![Line::from({
                let mut search_vec = vec![Span::styled(
                    SEARCH_TITLE,
                    if is_selected {
                        self.styles.table_header_style
                    } else {
                        self.styles.text_style
                    },
                )];
                search_vec.extend(query_with_cursor);

                search_vec
            })];

            // Text options shamelessly stolen from VS Code.
            let case_style = if !proc_widget_state.proc_search.query_options.ignore_case {
                self.styles.selected_text_style
            } else {
                self.styles.text_style
            };

            let whole_word_style = if proc_widget_state.proc_search.query_options.whole_word {
                self.styles.selected_text_style
            } else {
                self.styles.text_style
            };

            let regex_style = if proc_widget_state.proc_search.query_options.use_regex {
                self.styles.selected_text_style
            } else {
                self.styles.text_style
            };

            // TODO: [MOUSE] Mouse support for these in search
            // TODO: [MOVEMENT] Movement support for these in search
            let (case, whole, regex) = {
                cfg_if::cfg_if! {
                    if #[cfg(target_os = "macos")] {
                        ("Case(F1)", "Whole(F2)", "Regex(F3)")
                    } else {
                        ("Case(Alt+C)", "Whole(Alt+W)", "Regex(Alt+R)")
                    }
                }
            };
            let option_text = Line::from(vec![
                Span::styled(case, case_style),
                Span::raw("  "),
                Span::styled(whole, whole_word_style),
                Span::raw("  "),
                Span::styled(regex, regex_style),
            ]);

            search_text.push(Line::from(Span::styled(
                if let Some(err) = &proc_widget_state.proc_search.search_state.error_message {
                    err.as_str()
                } else {
                    ""
                },
                self.styles.invalid_query_style,
            )));
            search_text.push(option_text);

            let current_border_style =
                if proc_widget_state.proc_search.search_state.is_invalid_search {
                    self.styles.invalid_query_style
                } else if is_selected {
                    self.styles.highlighted_border_style
                } else {
                    self.styles.border_style
                };

            let process_search_block = {
                let mut block = widget_block(
                    is_basic,
                    is_selected,
                    self.styles.border_type,
                    self.styles.general_widget_style,
                )
                .border_style(current_border_style);

                if !is_basic {
                    block = block.title_top(
                        Line::styled(" Esc to close ", current_border_style).right_aligned(),
                    )
                }

                block
            };

            let margined_draw_loc = Layout::default()
                .constraints([Constraint::Percentage(100)])
                .horizontal_margin(u16::from(is_basic && !is_selected))
                .direction(Direction::Horizontal)
                .split(draw_loc)[0];

            f.render_widget(
                Paragraph::new(search_text)
                    .block(process_search_block)
                    .style(self.styles.text_style)
                    .alignment(Alignment::Left),
                margined_draw_loc,
            );

            if app_state.should_get_widget_bounds() {
                // Update draw loc in widget map
                if let Some(widget) = app_state.widget_map.get_mut(&widget_id) {
                    widget.top_left_corner = Some((margined_draw_loc.x, margined_draw_loc.y));
                    widget.bottom_right_corner = Some((
                        margined_draw_loc.x + margined_draw_loc.width,
                        margined_draw_loc.y + margined_draw_loc.height,
                    ));
                }
            }
        }
    }

    /// Draws the process sort box.
    /// - `widget_id` represents the widget ID of the sort box itself --- NOT
    ///   the process widget state that is stored.
    fn draw_sort_table(
        &self, f: &mut Frame<'_>, app_state: &mut App, draw_loc: Rect, widget_id: u64,
    ) {
        let should_get_widget_bounds = app_state.should_get_widget_bounds();
        if let Some(pws) = app_state
            .states
            .proc_state
            .widget_states
            .get_mut(&(widget_id - 2))
        {
            let recalculate_column_widths = should_get_widget_bounds || pws.force_rerender;

            let is_on_widget = widget_id == app_state.current_widget.widget_id;

            let draw_info = DrawInfo {
                loc: draw_loc,
                force_redraw: app_state.is_force_redraw,
                recalculate_column_widths,
                selection_state: SelectionState::new(app_state.is_expanded, is_on_widget),
            };

            pws.sort_table.draw(
                f,
                &draw_info,
                app_state.widget_map.get_mut(&widget_id),
                self,
            );
        }
    }
}

use tui::{Frame, layout::Rect};

use crate::{
    app,
    canvas::{
        Painter,
        components::data_table::{DrawInfo, SelectionState},
    },
};

impl Painter {
    pub fn draw_temp_table(
        &self, f: &mut Frame<'_>, app_state: &mut app::App, draw_loc: Rect, widget_id: u64,
    ) {
        let recalculate_column_widths = app_state.should_get_widget_bounds();
        if let Some(temp_widget_state) = app_state
            .states
            .temp_state
            .widget_states
            .get_mut(&widget_id)
        {
            let is_on_widget = app_state.current_widget.widget_id == widget_id;

            let draw_info = DrawInfo {
                loc: draw_loc,
                force_redraw: app_state.is_force_redraw,
                recalculate_column_widths,
                selection_state: SelectionState::new(app_state.is_expanded, is_on_widget),
            };

            temp_widget_state.table.draw(
                f,
                &draw_info,
                app_state.widget_map.get_mut(&widget_id),
                self,
            );
        }
    }
}

//! This is the main file to house data collection functions.
//!
//! TODO: Rename this to intake? Collection?

#[cfg(feature = "nvidia")]
pub mod nvidia;

#[cfg(all(target_os = "linux", feature = "gpu"))]
pub mod amd;

#[cfg(target_os = "linux")]
mod linux {
    pub mod utils;
}

#[cfg(feature = "battery")]
pub mod batteries;
pub mod cpu;
pub mod disks;
pub mod error;
pub mod memory;
pub mod network;
pub mod processes;
pub mod temperature;

use std::time::{Duration, Instant};

#[cfg(any(not(target_os = "windows"), feature = "gpu"))]
use processes::Pid;
#[cfg(feature = "battery")]
use starship_battery::{Battery, Manager};

use super::DataFilters;
use crate::app::layout_manager::UsedWidgets;
#[cfg(any(target_os = "linux", feature = "gpu"))]
use crate::utils::int_hash::IntHashMap;

// TODO: We can possibly reuse an internal buffer for this to reduce allocs.
#[derive(Clone, Debug)]
pub struct Data {
    pub collection_time: Instant,
    pub cpu: Option<cpu::CpuHarvest>,
    pub load_avg: Option<cpu::LoadAvgHarvest>,
    pub memory: Option<memory::MemData>,
    #[cfg(not(target_os = "windows"))]
    pub cache: Option<memory::MemData>,
    pub swap: Option<memory::MemData>,
    pub temperature_sensors: Option<Vec<temperature::TempSensorData>>,
    pub network: Option<network::NetworkHarvest>,
    pub list_of_processes: Option<Vec<processes::ProcessHarvest>>,
    pub disks: Option<Vec<disks::DiskHarvest>>,
    pub io: Option<disks::IoHarvest>,
    #[cfg(feature = "battery")]
    pub list_of_batteries: Option<Vec<batteries::BatteryData>>,
    #[cfg(feature = "zfs")]
    pub arc: Option<memory::MemData>,
    #[cfg(feature = "gpu")]
    pub gpu: Option<Vec<(String, memory::MemData)>>,
}

impl Default for Data {
    fn default() -> Self {
        Data {
            collection_time: Instant::now(),
            cpu: None,
            load_avg: None,
            memory: None,
            #[cfg(not(target_os = "windows"))]
            cache: None,
            swap: None,
            temperature_sensors: None,
            list_of_processes: None,
            disks: None,
            io: None,
            network: None,
            #[cfg(feature = "battery")]
            list_of_batteries: None,
            #[cfg(feature = "zfs")]
            arc: None,
            #[cfg(feature = "gpu")]
            gpu: None,
        }
    }
}

impl Data {
    pub fn cleanup(&mut self) {
        self.io = None;
        self.temperature_sensors = None;
        self.list_of_processes = None;
        self.disks = None;
        self.memory = None;
        self.swap = None;
        self.cpu = None;
        self.load_avg = None;

        if let Some(network) = &mut self.network {
            network.first_run_cleanup();
        }
        #[cfg(feature = "zfs")]
        {
            self.arc = None;
        }
        #[cfg(feature = "gpu")]
        {
            self.gpu = None;
        }
    }
}

/// A wrapper around the sysinfo data source. We use sysinfo for the following
/// data:
/// - CPU usage
/// - Memory usage
/// - Network usage
/// - Processes (non-Linux)
/// - Disk (anything outside of Linux, macOS, and FreeBSD)
/// - Temperatures (non-Linux)
#[derive(Debug)]
pub struct SysinfoSource {
    /// Handles CPU, memory, and processes.
    pub(crate) system: sysinfo::System,
    pub(crate) network: sysinfo::Networks,
    #[cfg(not(target_os = "linux"))]
    pub(crate) temps: sysinfo::Components,
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "freebsd")))]
    pub(crate) disks: sysinfo::Disks,
    #[cfg(target_os = "windows")]
    pub(crate) users: sysinfo::Users,
}

impl Default for SysinfoSource {
    fn default() -> Self {
        use sysinfo::*;

        Self {
            system: System::new(),
            network: Networks::new(),
            #[cfg(not(target_os = "linux"))]
            temps: Components::new(),
            #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "freebsd")))]
            disks: Disks::new(),
            #[cfg(target_os = "windows")]
            users: Users::new(),
        }
    }
}

#[derive(Debug)]
pub struct DataCollector {
    pub data: Data,
    sys: SysinfoSource,
    last_collection_time: Instant,
    widgets_to_harvest: UsedWidgets,
    filters: DataFilters,

    total_rx: u64,
    total_tx: u64,
    total_rx_packets: u64,
    total_tx_packets: u64,

    unnormalized_cpu: bool,
    use_current_cpu_total: bool,
    show_average_cpu: bool,
    get_process_threads: bool,

    last_list_collection_time: Instant,
    should_run_less_routine_tasks: bool,

    #[cfg(target_os = "linux")]
    prev_process_details: IntHashMap<Pid, processes::PrevProcDetails>,
    #[cfg(target_os = "linux")]
    prev_idle: f64,
    #[cfg(target_os = "linux")]
    prev_non_idle: f64,

    #[cfg(feature = "battery")]
    battery_manager: Option<Manager>,
    #[cfg(feature = "battery")]
    battery_list: Option<Vec<Battery>>,

    #[cfg(unix)]
    user_table: processes::UserTable,

    #[cfg(feature = "gpu")]
    gpu_pids: Option<Vec<IntHashMap<Pid, (u64, u32)>>>,
    #[cfg(feature = "gpu")]
    gpus_total_mem: Option<u64>,
    #[cfg(feature = "zfs")]
    free_arc_mem: bool,
}

const LESS_ROUTINE_TASK_TIME: Duration = Duration::from_secs(60);

impl DataCollector {
    pub fn new(filters: DataFilters) -> Self {
        // Initialize it to the past to force it to load on initialization.
        let now = Instant::now();
        let last_collection_time = now.checked_sub(LESS_ROUTINE_TASK_TIME * 10).unwrap_or(now);

        DataCollector {
            data: Data::default(),
            sys: SysinfoSource::default(),
            #[cfg(target_os = "linux")]
            prev_process_details: IntHashMap::default(),
            #[cfg(target_os = "linux")]
            prev_idle: 0_f64,
            #[cfg(target_os = "linux")]
            prev_non_idle: 0_f64,
            use_current_cpu_total: false,
            unnormalized_cpu: false,
            get_process_threads: false,
            last_collection_time,
            total_rx: 0,
            total_tx: 0,
            total_rx_packets: 0,
            total_tx_packets: 0,
            show_average_cpu: false,
            widgets_to_harvest: UsedWidgets::default(),
            #[cfg(feature = "battery")]
            battery_manager: None,
            #[cfg(feature = "battery")]
            battery_list: None,
            filters,
            #[cfg(unix)]
            user_table: Default::default(),
            #[cfg(feature = "gpu")]
            gpu_pids: None,
            #[cfg(feature = "gpu")]
            gpus_total_mem: None,
            #[cfg(feature = "zfs")]
            free_arc_mem: false,
            last_list_collection_time: last_collection_time,
            should_run_less_routine_tasks: true,
        }
    }

    /// Update the check for routine tasks like updating lists of batteries,
    /// cleanup, etc. This is useful for things that we don't want to update
    /// all the time.
    ///
    /// Note this should be set back to false if
    /// `self.last_list_collection_time` is updated.
    #[inline]
    fn run_less_routine_tasks(&mut self) {
        if self
            .data
            .collection_time
            .duration_since(self.last_list_collection_time)
            > LESS_ROUTINE_TASK_TIME
        {
            self.should_run_less_routine_tasks = true;
        }

        if self.should_run_less_routine_tasks {
            self.last_list_collection_time = self.data.collection_time;
        }
    }

    pub fn set_collection(&mut self, used_widgets: UsedWidgets) {
        self.widgets_to_harvest = used_widgets;
    }

    pub fn set_use_current_cpu_total(&mut self, use_current_cpu_total: bool) {
        self.use_current_cpu_total = use_current_cpu_total;
    }

    pub fn set_unnormalized_cpu(&mut self, unnormalized_cpu: bool) {
        self.unnormalized_cpu = unnormalized_cpu;
    }

    pub fn set_show_average_cpu(&mut self, show_average_cpu: bool) {
        self.show_average_cpu = show_average_cpu;
    }

    pub fn set_get_process_threads(&mut self, get_process_threads: bool) {
        self.get_process_threads = get_process_threads;
    }

    #[cfg(feature = "zfs")]
    pub fn set_free_arc_mem(&mut self, free_mem: bool) {
        self.free_arc_mem = free_mem;
    }

    /// Refresh sysinfo data. We use sysinfo for the following data:
    /// - CPU usage
    /// - Memory usage
    /// - Network usage
    /// - Processes (non-Linux)
    /// - Disk (Windows)
    /// - Temperatures (non-Linux)
    fn refresh_sysinfo_data(&mut self) {
        // Refresh the list of objects once every minute. If it's too frequent it can
        // cause segfaults.

        if self.widgets_to_harvest.use_cpu || self.widgets_to_harvest.use_proc {
            self.sys.system.refresh_cpu_all();
        }

        if self.widgets_to_harvest.use_mem || self.widgets_to_harvest.use_proc {
            self.sys.system.refresh_memory();
        }

        if self.widgets_to_harvest.use_net {
            self.sys.network.refresh(true);
        }

        // sysinfo is used on non-Linux systems for the following:
        // - Processes (users list as well for Windows)
        // - Disks (Windows only)
        // - Temperatures and temperature components list.
        #[cfg(not(target_os = "linux"))]
        {
            if self.widgets_to_harvest.use_proc {
                self.sys.system.refresh_processes_specifics(
                    sysinfo::ProcessesToUpdate::All,
                    true,
                    sysinfo::ProcessRefreshKind::everything()
                        .without_environ()
                        .without_cwd()
                        .without_root(),
                );

                // For Windows, sysinfo also handles the users list.
                #[cfg(target_os = "windows")]
                if self.should_run_less_routine_tasks {
                    self.sys.users.refresh();
                }
            }

            if self.widgets_to_harvest.use_temp {
                if self.should_run_less_routine_tasks {
                    self.sys.temps.refresh(true);
                }

                for component in self.sys.temps.iter_mut() {
                    component.refresh();
                }
            }

            #[cfg(target_os = "windows")]
            if self.widgets_to_harvest.use_disk {
                if self.should_run_less_routine_tasks {
                    self.sys.disks.refresh(true);
                }

                for disk in self.sys.disks.iter_mut() {
                    disk.refresh();
                }
            }
        }
    }

    /// Update and refresh data.
    ///
    /// TODO: separate refresh steps and update steps
    pub fn update_data(&mut self) {
        self.data.collection_time = Instant::now();

        self.run_less_routine_tasks();

        self.refresh_sysinfo_data();

        self.update_cpu_usage();
        self.update_memory_usage();
        self.update_temps();

        #[cfg(feature = "battery")]
        self.update_batteries();

        #[cfg(feature = "gpu")]
        self.update_gpus();

        self.update_processes();
        self.update_network_usage();
        self.update_disks();

        // Make sure to run this to refresh the setting.
        self.should_run_less_routine_tasks = false;

        // Update times for future reference.
        self.last_collection_time = self.data.collection_time;
    }

    /// Gets GPU data. Note this will usually append to other previously
    /// collected data fields at the moment.
    #[cfg(feature = "gpu")]
    #[inline]
    fn update_gpus(&mut self) {
        if self.widgets_to_harvest.use_gpu {
            let mut local_gpu: Vec<(String, memory::MemData)> = Vec::new();
            let mut local_gpu_pids: Vec<IntHashMap<Pid, (u64, u32)>> = Vec::new();
            let mut local_gpu_total_mem: u64 = 0;

            #[cfg(feature = "nvidia")]
            if let Some(data) =
                nvidia::get_nvidia_vecs(&self.filters.temp_filter, &self.widgets_to_harvest)
            {
                if let Some(mut temp) = data.temperature {
                    if let Some(sensors) = &mut self.data.temperature_sensors {
                        sensors.append(&mut temp);
                    } else {
                        self.data.temperature_sensors = Some(temp);
                    }
                }
                if let Some(mut mem) = data.memory {
                    local_gpu.append(&mut mem);
                }
                if let Some(mut proc) = data.procs {
                    local_gpu_pids.append(&mut proc.1);
                    local_gpu_total_mem += proc.0;
                }
            }

            #[cfg(target_os = "linux")]
            if let Some(data) =
                amd::get_amd_vecs(&self.widgets_to_harvest, self.last_collection_time)
            {
                if let Some(mut mem) = data.memory {
                    local_gpu.append(&mut mem);
                }
                if let Some(mut proc) = data.procs {
                    local_gpu_pids.append(&mut proc.1);
                    local_gpu_total_mem += proc.0;
                }
            }

            self.data.gpu = (!local_gpu.is_empty()).then_some(local_gpu);
            self.gpu_pids = (!local_gpu_pids.is_empty()).then_some(local_gpu_pids);
            self.gpus_total_mem = (local_gpu_total_mem > 0).then_some(local_gpu_total_mem);
        }
    }

    #[inline]
    fn update_cpu_usage(&mut self) {
        if self.widgets_to_harvest.use_cpu {
            self.data.cpu = cpu::get_cpu_data_list(&self.sys.system, self.show_average_cpu).ok();

            #[cfg(unix)]
            {
                self.data.load_avg = Some(cpu::get_load_avg());
            }
        }
    }

    #[inline]
    fn update_processes(&mut self) {
        if self.widgets_to_harvest.use_proc {
            if let Ok(mut process_list) = self.get_processes() {
                // NB: To avoid duplicate sorts on rerenders/events, we sort the processes by
                // PID here. We also want to avoid re-sorting *again* later on
                // if we're sorting by PID, since we already did it here!
                process_list.sort_unstable_by_key(|p| p.pid);
                self.data.list_of_processes = Some(process_list);
            }
        }
    }

    #[inline]
    fn update_temps(&mut self) {
        if self.widgets_to_harvest.use_temp {
            #[cfg(not(target_os = "linux"))]
            if let Ok(data) =
                temperature::get_temperature_data(&self.sys.temps, &self.filters.temp_filter)
            {
                self.data.temperature_sensors = data;
            }

            #[cfg(target_os = "linux")]
            if let Ok(data) = temperature::get_temperature_data(&self.filters.temp_filter) {
                self.data.temperature_sensors = data;
            }
        }
    }

    #[inline]
    fn update_memory_usage(&mut self) {
        if self.widgets_to_harvest.use_mem {
            self.data.memory = memory::get_ram_usage(&self.sys.system);

            #[cfg(feature = "zfs")]
            {
                #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                if let Some(arc) = memory::arc::get_arc_usage() {
                    if let Some(mem) = &mut self.data.memory {
                        if self.free_arc_mem {
                            if arc.0.used_bytes > arc.1 {
                                #[cfg(target_os = "linux")]
                                {
                                    mem.used_bytes -= arc.0.used_bytes.saturating_sub(arc.1); // keep arc min like htop
                                }
                                #[cfg(target_os = "freebsd")]
                                {
                                    mem.used_bytes += arc.1; // sysinfo subtracts arc_size on freebsd
                                }
                            } else {
                                #[cfg(target_os = "freebsd")]
                                {
                                    mem.used_bytes += arc.0.used_bytes;
                                }
                            }
                        } else {
                            #[cfg(target_os = "freebsd")]
                            {
                                mem.used_bytes += arc.0.used_bytes;
                            }
                        }
                    }

                    self.data.arc = Some(arc.0);
                }
            }

            #[cfg(not(target_os = "windows"))]
            if self.widgets_to_harvest.use_cache {
                self.data.cache = memory::get_cache_usage(&self.sys.system);
            }

            self.data.swap = memory::get_swap_usage(&self.sys.system);
        }
    }

    #[inline]
    fn update_network_usage(&mut self) {
        if self.widgets_to_harvest.use_net {
            let net_data = network::get_network_data(
                &self.sys.network,
                self.last_collection_time,
                &mut self.total_rx,
                &mut self.total_tx,
                &mut self.total_rx_packets,
                &mut self.total_tx_packets,
                self.data.collection_time,
                &self.filters.net_filter,
            );

            self.total_rx = net_data.total_rx;
            self.total_tx = net_data.total_tx;
            self.total_rx_packets = net_data.total_rx_packets;
            self.total_tx_packets = net_data.total_tx_packets;
            self.data.network = Some(net_data);
        }
    }

    /// Update battery information.
    ///
    /// If the battery manager is not initialized, it will attempt to initialize
    /// it if at least one battery is found.
    ///
    /// This function also refreshes the list of batteries if
    /// `self.should_run_less_routine_tasks` is true.
    #[inline]
    #[cfg(feature = "battery")]
    fn update_batteries(&mut self) {
        let battery_manager = match &self.battery_manager {
            Some(manager) => {
                // Also check if we need to refresh the list of batteries.
                if self.should_run_less_routine_tasks {
                    let battery_list = manager
                        .batteries()
                        .map(|batteries| batteries.filter_map(Result::ok).collect::<Vec<_>>());

                    if let Ok(battery_list) = battery_list {
                        if battery_list.is_empty() {
                            self.battery_list = None;
                        } else {
                            self.battery_list = Some(battery_list);
                        }
                    } else {
                        self.battery_list = None;
                    }
                }

                manager
            }
            None => {
                if let Ok(manager) = Manager::new() {
                    let Ok(batteries) = manager.batteries() else {
                        return;
                    };

                    let battery_list = batteries.filter_map(Result::ok).collect::<Vec<_>>();

                    if battery_list.is_empty() {
                        return;
                    }

                    self.battery_list = Some(battery_list);
                    self.battery_manager.insert(manager)
                } else {
                    return;
                }
            }
        };

        self.data.list_of_batteries = self
            .battery_list
            .as_mut()
            .map(|battery_list| batteries::refresh_batteries(battery_manager, battery_list));
    }

    #[inline]
    fn update_disks(&mut self) {
        if self.widgets_to_harvest.use_disk {
            self.data.disks = disks::get_disk_usage(self).ok();
            self.data.io = disks::get_io_usage().ok();
        }
    }

    /// Returns the total memory of the system.
    #[inline]
    fn total_memory(&self) -> u64 {
        if let Some(memory) = &self.data.memory {
            memory.total_bytes.get()
        } else {
            self.sys.system.total_memory()
        }
    }
}

#[cfg(target_os = "freebsd")]
/// Deserialize [libxo](https://www.freebsd.org/cgi/man.cgi?query=libxo&apropos=0&sektion=0&manpath=FreeBSD+13.1-RELEASE+and+Ports&arch=default&format=html) JSON data
fn deserialize_xo<T>(key: &str, data: &[u8]) -> Result<T, std::io::Error>
where
    T: serde::de::DeserializeOwned,
{
    let mut value: serde_json::Value = serde_json::from_slice(data)?;
    value
        .as_object_mut()
        .and_then(|map| map.remove(key))
        .ok_or_else(|| std::io::Error::other("key not found"))
        .and_then(|val| serde_json::from_value(val).map_err(|err| err.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_data_collection() {
        let mut collector = DataCollector::new(DataFilters {
            disk_filter: None,
            mount_filter: None,
            temp_filter: None,
            net_filter: None,
        });

        // #[cfg(feature = "battery")]
        // {
        //     collector.widgets_to_harvest.use_battery = true;
        // }

        // #[cfg(feature = "zfs")]
        // {
        //     collector.widgets_to_harvest.use_cache = true;
        // }

        // #[cfg(feature = "gpu")]
        // {
        //     collector.widgets_to_harvest.use_gpu = true;
        // }

        collector.widgets_to_harvest.use_cpu = true;
        collector.widgets_to_harvest.use_disk = true;
        collector.widgets_to_harvest.use_mem = true;
        collector.widgets_to_harvest.use_net = true;
        collector.widgets_to_harvest.use_proc = true;
        collector.widgets_to_harvest.use_temp = true;

        collector.update_data();

        let data = collector.data;

        assert!(!data.cpu.unwrap().is_empty());
        assert!(!data.disks.unwrap().is_empty());
        assert!(data.memory.is_some());
        assert!(data.network.is_some());
        assert!(!data.list_of_processes.unwrap().is_empty());
        assert!(data.temperature_sensors.is_some());
    }
}

mod amd_gpu_marketing;

use std::{
    cell::RefCell,
    fs::{self, read_to_string},
    num::NonZeroU64,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use super::linux::utils::is_device_awake;
use crate::{
    app::layout_manager::UsedWidgets,
    collection::{memory::MemData, processes::Pid},
    utils::int_hash::{IntHashMap, IntHashSet},
};

// TODO: May be able to clean up some of these, Option<Vec> for example is a bit
// redundant.
pub struct AmdGpuData {
    pub memory: Option<Vec<(String, MemData)>>,
    pub procs: Option<(u64, Vec<IntHashMap<Pid, (u64, u32)>>)>,
}

pub struct AmdGpuMemory {
    pub total: u64,
    pub used: u64,
}

#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct AmdGpuProc {
    pub vram_usage: u64,
    pub gfx_usage: u64,
    pub dma_usage: u64,
    pub enc_usage: u64,
    pub dec_usage: u64,
    pub uvd_usage: u64,
    pub vcn_usage: u64,
    pub vpe_usage: u64,
    pub compute_usage: u64,
}

// TODO: This is kind of a hack.
thread_local! {
    static PREV_PROC_DATA: RefCell<HashMap<PathBuf, IntHashMap<Pid, AmdGpuProc>>> = RefCell::new(HashMap::default());
    static LAST_CLEAN_COUNTER: RefCell<u32> = const { RefCell::new(0) };
}

fn get_amd_devs() -> Option<Vec<PathBuf>> {
    let mut devices = Vec::new();

    // read all PCI devices controlled by the AMDGPU module
    let Ok(paths) = fs::read_dir("/sys/module/amdgpu/drivers/pci:amdgpu") else {
        return None;
    };

    for path in paths {
        let Ok(path) = path else { continue };

        // test if it has a valid vendor path
        let device_path = path.path();
        if !device_path.is_dir() {
            continue;
        }

        // Skip if asleep to avoid wakeups.
        if !is_device_awake(&device_path) {
            continue;
        }

        // This will exist for GPUs but not others, this is how we find their kernel
        // name.
        let test_path = device_path.join("drm");
        if test_path.as_path().exists() {
            devices.push(device_path);
        }
    }

    if devices.is_empty() {
        None
    } else {
        Some(devices)
    }
}

pub fn get_amd_name(device_path: &Path) -> Option<String> {
    // get revision and device ids from sysfs
    let rev_path = device_path.join("revision");
    let dev_path = device_path.join("device");

    if !rev_path.exists() || !dev_path.exists() {
        return None;
    }

    // read and remove newlines, 0x0 suffix.
    let mut rev_data = read_to_string(rev_path).unwrap_or("0x00".to_string());
    let mut dev_data = read_to_string(dev_path).unwrap_or("0x0000".to_string());

    rev_data = rev_data.trim_end().to_string();
    dev_data = dev_data.trim_end().to_string();

    if let Some(stripped) = rev_data.strip_prefix("0x") {
        rev_data = stripped.to_string();
    }

    if let Some(stripped) = dev_data.strip_prefix("0x") {
        dev_data = stripped.to_string();
    }

    let revision_id = u32::from_str_radix(&rev_data, 16).unwrap_or(0);
    let device_id = u32::from_str_radix(&dev_data, 16).unwrap_or(0);

    if device_id == 0 {
        return None;
    }

    // if it exists in our local database, use that name
    amd_gpu_marketing::AMD_GPU_MARKETING_NAME
        .iter()
        .find(|(did, rid, _)| (did, rid) == (&device_id, &revision_id))
        .map(|tuple| tuple.2.to_string())
}

fn get_amd_vram(device_path: &Path) -> Option<AmdGpuMemory> {
    // get vram memory info from sysfs
    let vram_total_path = device_path.join("mem_info_vram_total");
    let vram_used_path = device_path.join("mem_info_vram_used");

    let Ok(mut vram_total_data) = read_to_string(vram_total_path) else {
        return None;
    };
    let Ok(mut vram_used_data) = read_to_string(vram_used_path) else {
        return None;
    };

    // read and remove newlines
    vram_total_data = vram_total_data.trim_end().to_string();
    vram_used_data = vram_used_data.trim_end().to_string();

    let Ok(vram_total) = vram_total_data.parse::<u64>() else {
        return None;
    };
    let Ok(vram_used) = vram_used_data.parse::<u64>() else {
        return None;
    };

    Some(AmdGpuMemory {
        total: vram_total,
        used: vram_used,
    })
}

// from amdgpu_top: https://github.com/Umio-Yasuno/amdgpu_top/blob/c961cf6625c4b6d63fda7f03348323048563c584/crates/libamdgpu_top/src/stat/fdinfo/proc_info.rs#L114
fn diff_usage(pre: u64, cur: u64, interval: &Duration) -> u64 {
    use std::ops::Mul;

    let diff_ns = if pre == 0 || cur < pre {
        return 0;
    } else {
        cur.saturating_sub(pre) as u128
    };

    diff_ns
        .mul(100)
        .checked_div(interval.as_nanos())
        .unwrap_or(0) as u64
}

// from amdgpu_top: https://github.com/Umio-Yasuno/amdgpu_top/blob/c961cf6625c4b6d63fda7f03348323048563c584/crates/libamdgpu_top/src/stat/fdinfo/proc_info.rs#L13-L27
fn get_amdgpu_pid_fds(pid: Pid, device_path: Vec<PathBuf>) -> Option<Vec<u32>> {
    let Ok(fd_list) = fs::read_dir(format!("/proc/{pid}/fd/")) else {
        return None;
    };

    let valid_fds: Vec<u32> = fd_list
        .filter_map(|fd_link| {
            let dir_entry = fd_link.map(|fd_link| fd_link.path()).ok()?;
            let link = fs::read_link(&dir_entry).ok()?;

            // e.g. "/dev/dri/renderD128" or "/dev/dri/card0"
            if device_path.iter().any(|path| link.starts_with(path)) {
                dir_entry.file_name()?.to_str()?.parse::<u32>().ok()
            } else {
                None
            }
        })
        .collect();

    if valid_fds.is_empty() {
        None
    } else {
        Some(valid_fds)
    }
}

fn get_amdgpu_drm(device_path: &Path) -> Option<Vec<PathBuf>> {
    let mut drm_devices = Vec::new();
    let drm_root = device_path.join("drm");

    let Ok(drm_paths) = fs::read_dir(drm_root) else {
        return None;
    };

    for drm_dir in drm_paths {
        let Ok(drm_dir) = drm_dir else {
            continue;
        };

        // attempt to get the device renderer name
        let drm_name = drm_dir.file_name();
        let Some(drm_name) = drm_name.to_str() else {
            continue;
        };

        // construct driver device path if valid
        if !drm_name.starts_with("card") && !drm_name.starts_with("render") {
            continue;
        }

        drm_devices.push(PathBuf::from(format!("/dev/dri/{drm_name}")));
    }

    if drm_devices.is_empty() {
        None
    } else {
        Some(drm_devices)
    }
}

fn get_amd_fdinfo(device_path: &Path) -> Option<IntHashMap<Pid, AmdGpuProc>> {
    let mut fdinfo = IntHashMap::default();

    let drm_paths = get_amdgpu_drm(device_path)?;

    let Ok(proc_dir) = fs::read_dir("/proc") else {
        return None;
    };

    let pids: Vec<Pid> = proc_dir
        .filter_map(|dir_entry| {
            // check if pid is valid
            let dir_entry = dir_entry.ok()?;
            let metadata = dir_entry.metadata().ok()?;

            if !metadata.is_dir() {
                return None;
            }

            let pid = dir_entry.file_name().to_str()?.parse::<Pid>().ok()?;

            // skip init process
            if pid == 1 {
                return None;
            }

            Some(pid)
        })
        .collect();

    for pid in pids {
        // collect file descriptors that point to our device renderers
        let Some(fds) = get_amdgpu_pid_fds(pid, drm_paths.clone()) else {
            continue;
        };

        let mut usage: AmdGpuProc = Default::default();

        let mut observed_ids: HashSet<usize> = HashSet::default();

        for fd in fds {
            let fdinfo_path = format!("/proc/{pid}/fdinfo/{fd}");
            let Ok(fdinfo_data) = read_to_string(fdinfo_path) else {
                continue;
            };

            let mut fdinfo_lines = fdinfo_data
                .lines()
                .skip_while(|l| !l.starts_with("drm-client-id"));
            if let Some(id) = fdinfo_lines.next().and_then(|fdinfo_line| {
                const LEN: usize = "drm-client-id:\t".len();
                fdinfo_line.get(LEN..)?.parse().ok()
            }) {
                if !observed_ids.insert(id) {
                    continue;
                }
            } else {
                continue;
            }

            for fdinfo_line in fdinfo_lines {
                let Some(fdinfo_separator_index) = fdinfo_line.find(':') else {
                    continue;
                };

                let (fdinfo_keyword, mut fdinfo_value) =
                    fdinfo_line.split_at(fdinfo_separator_index);
                fdinfo_value = &fdinfo_value[1..];

                fdinfo_value = fdinfo_value.trim();
                if let Some(fdinfo_value_space_index) = fdinfo_value.find(' ') {
                    fdinfo_value = &fdinfo_value[..fdinfo_value_space_index];
                };

                let Ok(fdinfo_value_num) = fdinfo_value.parse::<u64>() else {
                    continue;
                };

                match fdinfo_keyword {
                    "drm-engine-gfx" => usage.gfx_usage += fdinfo_value_num,
                    "drm-engine-dma" => usage.dma_usage += fdinfo_value_num,
                    "drm-engine-dec" => usage.dec_usage += fdinfo_value_num,
                    "drm-engine-enc" => usage.enc_usage += fdinfo_value_num,
                    "drm-engine-enc_1" => usage.uvd_usage += fdinfo_value_num,
                    "drm-engine-jpeg" => usage.vcn_usage += fdinfo_value_num,
                    "drm-engine-vpe" => usage.vpe_usage += fdinfo_value_num,
                    "drm-engine-compute" => usage.compute_usage += fdinfo_value_num,
                    "drm-memory-vram" => usage.vram_usage += fdinfo_value_num << 10, // KiB -> B
                    _ => {}
                };
            }
        }

        if usage != Default::default() {
            fdinfo.insert(pid, usage);
        }
    }

    Some(fdinfo)
}

pub fn get_amd_vecs(widgets_to_harvest: &UsedWidgets, prev_time: Instant) -> Option<AmdGpuData> {
    let device_path_list = get_amd_devs()?;
    let interval = Instant::now().duration_since(prev_time);
    let num_gpu = device_path_list.len();
    let mut mem_vec = Vec::with_capacity(num_gpu);
    let mut proc_vec = Vec::with_capacity(num_gpu);
    let mut total_mem = 0;

    PREV_PROC_DATA.with_borrow_mut(|prev_proc_data| {
        let device_path_set = device_path_list.iter().cloned().collect::<HashSet<_>>();
        prev_proc_data.retain(|k, _| device_path_set.contains(k));
    });

    for device_path in device_path_list {
        let device_name = get_amd_name(&device_path)
            .unwrap_or(amd_gpu_marketing::AMDGPU_DEFAULT_NAME.to_string());

        if let Some(mem) = get_amd_vram(&device_path) {
            if widgets_to_harvest.use_mem {
                if let Some(total_bytes) = NonZeroU64::new(mem.total) {
                    mem_vec.push((
                        device_name.clone(),
                        MemData {
                            total_bytes,
                            used_bytes: mem.used,
                        },
                    ));
                }
            }

            total_mem += mem.total
        }

        if widgets_to_harvest.use_proc {
            if let Some(procs) = get_amd_fdinfo(&device_path) {
                PREV_PROC_DATA.with_borrow_mut(|prev_proc_data| {
                    let prev_fdinfo = prev_proc_data.entry(device_path).or_default();
                    let mut seen_pids = IntHashSet::default();

                    let mut procs_map = IntHashMap::default();
                    for (proc_pid, proc_usage) in procs {
                        seen_pids.insert(proc_pid);
                        if let Some(prev_usage) = prev_fdinfo.get_mut(&proc_pid) {
                            // calculate deltas
                            let gfx_usage =
                                diff_usage(prev_usage.gfx_usage, proc_usage.gfx_usage, &interval);
                            let dma_usage =
                                diff_usage(prev_usage.dma_usage, proc_usage.dma_usage, &interval);
                            let enc_usage =
                                diff_usage(prev_usage.enc_usage, proc_usage.enc_usage, &interval);
                            let dec_usage =
                                diff_usage(prev_usage.dec_usage, proc_usage.dec_usage, &interval);
                            let uvd_usage =
                                diff_usage(prev_usage.uvd_usage, proc_usage.uvd_usage, &interval);
                            let vcn_usage =
                                diff_usage(prev_usage.vcn_usage, proc_usage.vcn_usage, &interval);
                            let vpe_usage =
                                diff_usage(prev_usage.vpe_usage, proc_usage.vpe_usage, &interval);

                            // combined usage
                            let gpu_util_wide = gfx_usage
                                + dma_usage
                                + enc_usage
                                + dec_usage
                                + uvd_usage
                                + vcn_usage
                                + vpe_usage;

                            let gpu_util: u32 = gpu_util_wide.try_into().unwrap_or(0);

                            if gpu_util > 0 || proc_usage.vram_usage > 0 {
                                procs_map.insert(proc_pid, (proc_usage.vram_usage, gpu_util));
                            }

                            *prev_usage = proc_usage;
                        } else {
                            prev_fdinfo.insert(proc_pid, proc_usage);
                        }
                    }

                    prev_fdinfo.retain(|k, _| seen_pids.contains(k));

                    if !procs_map.is_empty() {
                        proc_vec.push(procs_map);
                    }
                });
            }
        }
    }

    // Bit of a hacky way to keep this trimmed. Ain't pretty but it should work.
    LAST_CLEAN_COUNTER.with_borrow_mut(|counter| {
        *counter += 1;

        if *counter >= 300 {
            PREV_PROC_DATA.with_borrow_mut(|prev_proc_data| {
                for prev_fdinfo in prev_proc_data.values_mut() {
                    prev_fdinfo.shrink_to_fit();
                }

                prev_proc_data.shrink_to_fit();
            });

            *counter = 0;
        }
    });

    Some(AmdGpuData {
        memory: (!mem_vec.is_empty()).then_some(mem_vec),
        procs: (!proc_vec.is_empty()).then_some((total_mem, proc_vec)),
    })
}

// from https://github.com/GPUOpen-Tools/device_info/blob/master/DeviceInfo.cpp

pub const AMDGPU_DEFAULT_NAME: &str = "AMD Radeon Graphics";

pub const AMD_GPU_MARKETING_NAME: &[(u32, u32, &str)] = &[
    (0x6798, 0x00, "AMD Radeon R9 200 / HD 7900"),
    (0x6799, 0x00, "AMD Radeon HD 7900"),
    (0x679A, 0x00, "AMD Radeon HD 7900"),
    (0x679B, 0x00, "AMD Radeon HD 7900"),
    (0x679E, 0x00, "AMD Radeon HD 7800"),
    (0x6780, 0x00, "AMD FirePro W9000"),
    (0x6784, 0x00, "ATI FirePro V"),
    (0x6788, 0x00, "ATI FirePro V"),
    (0x678A, 0x00, "AMD FirePro W8000"),
    (0x6818, 0x00, "AMD Radeon HD 7800"),
    (0x6819, 0x00, "AMD Radeon HD 7800"),
    (0x6808, 0x00, "AMD FirePro W7000"),
    (0x6809, 0x00, "ATI FirePro W5000"),
    (0x684C, 0x00, "ATI FirePro V"),
    (0x6800, 0x00, "AMD Radeon HD 7970M"),
    (0x6801, 0x00, "AMD Radeon HD8970M"),
    (0x6806, 0x00, "AMD Radeon R9 M290X"),
    (0x6810, 0x00, "AMD Radeon R9 200"),
    (0x6810, 0x81, "AMD Radeon R9 370"),
    (0x6811, 0x00, "AMD Radeon R9 200"),
    (0x6811, 0x81, "AMD Radeon R7 370"),
    (0x6820, 0x00, "AMD Radeon R9 M275X"),
    (0x6820, 0x81, "AMD Radeon R9 M375"),
    (0x6820, 0x83, "AMD Radeon R9 M375X"),
    (0x6821, 0x00, "AMD Radeon R9 M200X"),
    (0x6821, 0x83, "AMD Radeon R9 M370X"),
    (0x6821, 0x87, "AMD Radeon R7 M380"),
    (0x6822, 0x00, "AMD Radeon E8860"),
    (0x6823, 0x00, "AMD Radeon R9 M200X"),
    (0x6825, 0x00, "AMD Radeon HD 7800M"),
    (0x6826, 0x00, "AMD Radeon HD 7700M"),
    (0x6827, 0x00, "AMD Radeon HD 7800M"),
    (0x682B, 0x00, "AMD Radeon HD 8800M"),
    (0x682B, 0x87, "AMD Radeon R9 M360"),
    (0x682D, 0x00, "AMD Radeon HD 7700M"),
    (0x682F, 0x00, "AMD Radeon HD 7700M"),
    (0x6828, 0x00, "AMD FirePro W600"),
    (0x682C, 0x00, "AMD FirePro W4100"),
    (0x6830, 0x00, "AMD Radeon 7800M"),
    (0x6831, 0x00, "AMD Radeon 7700M"),
    (0x6835, 0x00, "AMD Radeon R7 Series / HD 9000"),
    (0x6837, 0x00, "AMD Radeon HD 7700"),
    (0x683D, 0x00, "AMD Radeon HD 7700"),
    (0x683F, 0x00, "AMD Radeon HD 7700"),
    (0x6608, 0x00, "AMD FirePro W2100"),
    (0x6610, 0x00, "AMD Radeon R7 200"),
    (0x6610, 0x81, "AMD Radeon R7 350"),
    (0x6610, 0x83, "AMD Radeon R5 340"),
    (0x6610, 0x87, "AMD Radeon R7 200"),
    (0x6611, 0x00, "AMD Radeon R7 200"),
    (0x6611, 0x87, "AMD Radeon R7 200"),
    (0x6613, 0x00, "AMD Radeon R7 200"),
    (0x6617, 0x00, "AMD Radeon R7 240"),
    (0x6617, 0x87, "AMD Radeon R7 200"),
    (0x6617, 0xC7, "AMD Radeon R7 240"),
    (0x6600, 0x00, "AMD Radeon HD 8600/8700M"),
    (0x6600, 0x81, "AMD Radeon R7 M370"),
    (0x6601, 0x00, "AMD Radeon HD 8500M/8700M"),
    (0x6604, 0x00, "AMD Radeon R7 M265"),
    (0x6604, 0x81, "AMD Radeon R7 M350"),
    (0x6605, 0x00, "AMD Radeon R7 M260"),
    (0x6605, 0x81, "AMD Radeon R7 M340"),
    (0x6606, 0x00, "AMD Radeon HD 8790M"),
    (0x6607, 0x00, "AMD Radeon R5 M240"),
    (0x6660, 0x00, "AMD Radeon HD 8600M"),
    (0x6660, 0x81, "AMD Radeon R5 M335"),
    (0x6660, 0x83, "AMD Radeon R5 M330"),
    (0x6663, 0x00, "AMD Radeon HD 8500M"),
    (0x6663, 0x83, "AMD Radeon R5 M320"),
    (0x6664, 0x00, "AMD Radeon R5 M200"),
    (0x6665, 0x00, "AMD Radeon R5 M230"),
    (0x6665, 0x83, "AMD Radeon R5 M320"),
    (0x6665, 0xC3, "AMD Radeon R5 M435"),
    (0x6666, 0x00, "AMD Radeon R5 M200"),
    (0x6667, 0x00, "AMD Radeon R5 M200"),
    (0x666F, 0x00, "AMD Radeon HD 8500M"),
    (0x6649, 0x00, "AMD FirePro W5100"),
    (0x6658, 0x00, "AMD Radeon R7 200"),
    (0x665C, 0x00, "AMD Radeon HD 7700"),
    (0x665D, 0x00, "AMD Radeon R7 200"),
    (0x665F, 0x81, "AMD Radeon R7 360"),
    (0x665F, 0x81, "AMD Radeon R7 360"),
    (0x6640, 0x00, "AMD Radeon HD 8950"),
    (0x6640, 0x80, "AMD Radeon R9 M380"),
    (0x6646, 0x00, "AMD Radeon R9 M280X"),
    (0x6646, 0x80, "AMD Radeon R9 M385"),
    (0x6647, 0x00, "AMD Radeon R9 M200X"),
    (0x6647, 0x80, "AMD Radeon R9 M380"),
    (0x67A0, 0x00, "AMD FirePro W9100"),
    (0x67A1, 0x00, "AMD FirePro W8100"),
    (0x67B0, 0x00, "AMD Radeon R9 200"),
    (0x67B0, 0x80, "AMD Radeon R9 390"),
    (0x67B1, 0x00, "AMD Radeon R9 200"),
    (0x67B1, 0x80, "AMD Radeon R9 390"),
    (0x67B9, 0x00, "AMD Radeon R9 200"),
    (0x1309, 0x00, "AMD Radeon R7"),
    (0x130A, 0x00, "AMD Radeon R6"),
    (0x130C, 0x00, "AMD Radeon R7"),
    (0x130D, 0x00, "AMD Radeon R6"),
    (0x130E, 0x00, "AMD Radeon R5"),
    (0x130F, 0x00, "AMD Radeon R7"),
    (0x130F, 0xD4, "AMD Radeon R7"),
    (0x130F, 0xD5, "AMD Radeon R7"),
    (0x130F, 0xD6, "AMD Radeon R7"),
    (0x130F, 0xD7, "AMD Radeon R7"),
    (0x1313, 0x00, "AMD Radeon R7"),
    (0x1313, 0xD4, "AMD Radeon R7"),
    (0x1313, 0xD5, "AMD Radeon R7"),
    (0x1313, 0xD6, "AMD Radeon R7"),
    (0x1315, 0x00, "AMD Radeon R5"),
    (0x1315, 0xD4, "AMD Radeon R5"),
    (0x1315, 0xD5, "AMD Radeon R5"),
    (0x1315, 0xD6, "AMD Radeon R5"),
    (0x1315, 0xD7, "AMD Radeon R5"),
    (0x1318, 0x00, "AMD Radeon R5"),
    (0x131C, 0x00, "AMD Radeon R7"),
    (0x131D, 0x00, "AMD Radeon R6"),
    (0x130B, 0x00, "AMD Radeon R4"),
    (0x1316, 0x00, "AMD Radeon R5"),
    (0x131B, 0x00, "AMD Radeon R4"),
    (0x9830, 0x00, "AMD Radeon HD 8400 / R3"),
    (0x9831, 0x00, "AMD Radeon HD 8400E"),
    (0x9832, 0x00, "AMD Radeon HD 8330"),
    (0x9833, 0x00, "AMD Radeon HD 8330E"),
    (0x9834, 0x00, "AMD Radeon HD 8210"),
    (0x9835, 0x00, "AMD Radeon HD 8210E"),
    (0x9836, 0x00, "AMD Radeon HD 8200 / R3"),
    (0x9837, 0x00, "AMD Radeon HD 8280E"),
    (0x9838, 0x00, "AMD Radeon HD 8200 / R3"),
    (0x9839, 0x00, "AMD Radeon HD 8180"),
    (0x983D, 0x00, "AMD Radeon HD 8250"),
    (0x9850, 0x00, "AMD Radeon R3"),
    (0x9850, 0x03, "AMD Radeon R3"),
    (0x9850, 0x40, "AMD Radeon R2"),
    (0x9850, 0x45, "AMD Radeon R3"),
    (0x9851, 0x00, "AMD Radeon R4"),
    (0x9851, 0x01, "AMD Radeon R5E"),
    (0x9851, 0x05, "AMD Radeon R5"),
    (0x9851, 0x06, "AMD Radeon R5E"),
    (0x9851, 0x40, "AMD Radeon R4"),
    (0x9851, 0x45, "AMD Radeon R5"),
    (0x9852, 0x00, "AMD Radeon R2"),
    (0x9852, 0x40, "AMD Radeon E1"),
    (0x9853, 0x00, "AMD Radeon R2"),
    (0x9853, 0x01, "AMD Radeon R4E"),
    (0x9853, 0x03, "AMD Radeon R2"),
    (0x9853, 0x05, "AMD Radeon R1E"),
    (0x9853, 0x06, "AMD Radeon R1E"),
    (0x9853, 0x40, "AMD Radeon R2"),
    (0x9853, 0x07, "AMD Radeon R1E"),
    (0x9853, 0x08, "AMD Radeon R1E"),
    (0x9854, 0x00, "AMD Radeon R3"),
    (0x9854, 0x01, "AMD Radeon R3E"),
    (0x9854, 0x02, "AMD Radeon R3"),
    (0x9854, 0x05, "AMD Radeon R2"),
    (0x9854, 0x06, "AMD Radeon R4"),
    (0x9854, 0x07, "AMD Radeon R3"),
    (0x9855, 0x02, "AMD Radeon R6"),
    (0x9855, 0x05, "AMD Radeon R4"),
    (0x9856, 0x07, "AMD Radeon R1E"),
    (0x9856, 0x00, "AMD Radeon R2"),
    (0x9856, 0x01, "AMD Radeon R2E"),
    (0x9856, 0x02, "AMD Radeon R2"),
    (0x9856, 0x05, "AMD Radeon R1E"),
    (0x9856, 0x06, "AMD Radeon R2"),
    (0x9856, 0x07, "AMD Radeon R1E"),
    (0x9856, 0x08, "AMD Radeon R1E"),
    (0x9856, 0x13, "AMD Radeon R1E"),
    (0x6900, 0x00, "AMD Radeon R7 M260"),
    (0x6900, 0x81, "AMD Radeon R7 M360"),
    (0x6900, 0x83, "AMD Radeon R7 M340"),
    (0x6900, 0xC1, "AMD Radeon R5 M465"),
    (0x6900, 0xC3, "AMD Radeon R5 M445"),
    (0x6900, 0xD1, "AMD Radeon 530"),
    (0x6900, 0xD3, "AMD Radeon 530"),
    (0x6901, 0x00, "AMD Radeon R5 M255"),
    (0x6902, 0x00, "AMD Radeon"),
    (0x6907, 0x00, "AMD Radeon R5 M255"),
    (0x6907, 0x87, "AMD Radeon R5 M315"),
    (0x6920, 0x00, "AMD Radeon R9 M395X"),
    (0x6920, 0x01, "AMD Radeon R9 M390X"),
    (0x6921, 0x00, "AMD Radeon R9 M390X"),
    (0x6929, 0x00, "AMD FirePro S7150"),
    (0x6929, 0x01, "AMD FirePro S7100X"),
    (0x692B, 0x00, "AMD FirePro W7100"),
    (0x692F, 0x00, "AMD MxGPU"),
    (0x692F, 0x01, "AMD MxGPU"),
    (0x6930, 0xF0, "AMD MxGPU"),
    (0x6938, 0x00, "AMD Radeon R9 200"),
    (0x6938, 0xF1, "AMD Radeon R9 380"),
    (0x6938, 0xF0, "AMD Radeon R9 200"),
    (0x6939, 0x00, "AMD Radeon R9 200"),
    (0x6939, 0xF0, "AMD Radeon R9 200"),
    (0x6939, 0xF1, "AMD Radeon R9 380"),
    (0x9874, 0xC4, "AMD Radeon R7"),
    (0x9874, 0xC5, "AMD Radeon R6"),
    (0x9874, 0xC6, "AMD Radeon R6"),
    (0x9874, 0xC7, "AMD Radeon R5"),
    (0x9874, 0x81, "AMD Radeon R6"),
    (0x9874, 0x84, "AMD Radeon R7"),
    (0x9874, 0x85, "AMD Radeon R6"),
    (0x9874, 0x87, "AMD Radeon R5"),
    (0x9874, 0x88, "AMD Radeon R7E"),
    (0x9874, 0x89, "AMD Radeon R6E"),
    (0x9874, 0xC8, "AMD Radeon R7"),
    (0x9874, 0xC9, "AMD Radeon R7"),
    (0x9874, 0xCA, "AMD Radeon R5"),
    (0x9874, 0xCB, "AMD Radeon R5"),
    (0x9874, 0xCC, "AMD Radeon R7"),
    (0x9874, 0xCD, "AMD Radeon R7"),
    (0x9874, 0xCE, "AMD Radeon R5"),
    (0x9874, 0xE1, "AMD Radeon R7"),
    (0x9874, 0xE2, "AMD Radeon R7"),
    (0x9874, 0xE3, "AMD Radeon R7"),
    (0x9874, 0xE4, "AMD Radeon R7"),
    (0x9874, 0xE5, "AMD Radeon R5"),
    (0x9874, 0xE6, "AMD Radeon R5"),
    (0x7300, 0xC1, "AMD FirePro S9300 x2"),
    (0x7300, 0xC8, "AMD Radeon R9 Fury"),
    (0x7300, 0xC9, "AMD Radeon Pro Duo"),
    (0x7300, 0xCA, "AMD Radeon R9 Fury"),
    (0x7300, 0xCB, "AMD Radeon R9 Fury"),
    (0x730F, 0xC9, "AMD MxGPU"),
    (0x98E4, 0x80, "AMD Radeon R5E"),
    (0x98E4, 0x81, "AMD Radeon R4E"),
    (0x98E4, 0x83, "AMD Radeon R2E"),
    (0x98E4, 0x84, "AMD Radeon R2E"),
    (0x98E4, 0x86, "AMD Radeon R1E"),
    (0x98E4, 0xC0, "AMD Radeon R4"),
    (0x98E4, 0xC1, "AMD Radeon R5"),
    (0x98E4, 0xC2, "AMD Radeon R4"),
    (0x98E4, 0xC4, "AMD Radeon R5"),
    (0x98E4, 0xC6, "AMD Radeon R5"),
    (0x98E4, 0xC8, "AMD Radeon R4"),
    (0x98E4, 0xC9, "AMD Radeon R4"),
    (0x98E4, 0xCA, "AMD Radeon R5"),
    (0x98E4, 0xD0, "AMD Radeon R2"),
    (0x98E4, 0xD1, "AMD Radeon R2"),
    (0x98E4, 0xD2, "AMD Radeon R2"),
    (0x98E4, 0xD4, "AMD Radeon R2"),
    (0x98E4, 0xD9, "AMD Radeon R5"),
    (0x98E4, 0xDA, "AMD Radeon R5"),
    (0x98E4, 0xDB, "AMD Radeon R3"),
    (0x98E4, 0xE1, "AMD Radeon R3"),
    (0x98E4, 0xE2, "AMD Radeon R3"),
    (0x98E4, 0xE9, "AMD Radeon R4"),
    (0x98E4, 0xEA, "AMD Radeon R4"),
    (0x98E4, 0xEB, "AMD Radeon R4"),
    (0x98E4, 0xEB, "AMD Radeon R3"),
    (0x67C0, 0x00, "AMD Radeon Pro WX 7100"),
    (0x67C0, 0x80, "AMD Radeon E9550"),
    (0x67C2, 0x01, "AMD Radeon Pro V7350x2"),
    (0x67C2, 0x02, "AMD Radeon Pro V7300X"),
    (0x67C4, 0x00, "AMD Radeon Pro WX 7100"),
    (0x67C4, 0x80, "AMD Radeon Embedded E9560"),
    (0x67C7, 0x00, "AMD Radeon Pro WX 5100"),
    (0x67C7, 0x80, "AMD Radeon Embedded E9390"),
    (0x67D0, 0x01, "AMD Radeon Pro V7350x2"),
    (0x67FF, 0xE3, "AMD Radeon E9550"),
    (0x67FF, 0xF3, "AMD Radeon Pro E9565"),
    (0x67FF, 0xF7, "AMD Radeon Pro WX 5100"),
    (0x67D0, 0x02, "AMD Radeon Pro V7300X"),
    (0x67DF, 0xC4, "AMD Radeon RX 480"),
    (0x67DF, 0xC5, "AMD Radeon RX 470"),
    (0x67DF, 0xC7, "AMD Radeon RX 480"),
    (0x67DF, 0xCF, "AMD Radeon RX 470"),
    (0x67DF, 0xFF, "AMD Radeon RX 470"),
    (0x67FF, 0xE7, "AMD Radeon Embedded E9390"),
    (0x67DF, 0xC0, "AMD Radeon Pro 580X"),
    (0x67DF, 0xC1, "AMD Radeon RX 580"),
    (0x67DF, 0xC2, "AMD Radeon RX 570"),
    (0x67DF, 0xC3, "AMD Radeon RX 580"),
    (0x67DF, 0xC6, "AMD Radeon RX 570"),
    (0x67DF, 0xC7, "AMD Radeon RX 480"),
    (0x67DF, 0xCF, "AMD Radeon RX 470"),
    (0x67DF, 0xD7, "AMD Radeon RX 470"),
    (0x67DF, 0xE0, "AMD Radeon RX 470"),
    (0x67DF, 0xE1, "AMD Radeon RX 590"),
    (0x67DF, 0xE3, "AMD Radeon RX"),
    (0x67DF, 0xE7, "AMD Radeon RX 580"),
    (0x67DF, 0xEB, "AMD Radeon Pro 580X"),
    (0x67DF, 0xEF, "AMD Radeon RX 570"),
    (0x67DF, 0xF7, "AMD P30PH"),
    (0x67DF, 0xFF, "AMD Radeon RX 470"),
    (0x6FDF, 0xEF, "AMD Radeon RX 580 2048SP"),
    (0x67E0, 0x00, "AMD Radeon Pro WX"),
    (0x67E3, 0x00, "AMD Radeon Pro WX 4100"),
    (0x67E8, 0x00, "AMD Radeon Pro WX"),
    (0x67E8, 0x01, "AMD Radeon Pro WX"),
    (0x67E8, 0x80, "AMD Radeon E9260"),
    (0x67EB, 0x00, "AMD Radeon Pro V5300X"),
    (0x67EF, 0xC0, "AMD Radeon RX 560"),
    (0x67EF, 0xC1, "AMD Radeon RX 560"),
    (0x67EF, 0xC5, "AMD Radeon RX 560"),
    (0x67EF, 0xC7, "AMD Radeon 550"),
    (0x67EF, 0xCF, "AMD Radeon RX 460"),
    (0x67EF, 0xEF, "AMD Radeon 550"),
    (0x67FF, 0xC0, "AMD Radeon Pro 465"),
    (0x67FF, 0xC1, "AMD Radeon RX 560"),
    (0x67EF, 0xC2, "AMD Radeon Pro"),
    (0x67EF, 0xE3, "AMD Radeon Pro"),
    (0x67EF, 0xE5, "AMD Radeon RX 560"),
    (0x67EF, 0xE7, "AMD Radeon RX 560"),
    (0x67EF, 0xE0, "AMD Radeon RX 560"),
    (0x67EF, 0xFF, "AMD Radeon RX 460"),
    (0x67FF, 0xCF, "AMD Radeon RX 560"),
    (0x67FF, 0xEF, "AMD Radeon RX 560"),
    (0x67FF, 0xFF, "AMD Radeon RX550/550"),
    (0x6980, 0x00, "AMD Radeon Pro WX 3100"),
    (0x6981, 0x00, "AMD Radeon Pro WX 3200"),
    (0x6981, 0x01, "AMD Radeon Pro WX 3200"),
    (0x6981, 0x10, "AMD Radeon Pro WX 3200"),
    (0x6985, 0x00, "AMD Radeon Pro WX 3100"),
    (0x6986, 0x00, "AMD Radeon Pro WX 2100"),
    (0x6987, 0x80, "AMD Embedded Radeon E9171"),
    (0x6987, 0xC0, "AMD Radeon 550X"),
    (0x6987, 0xC1, "AMD Radeon RX 640"),
    (0x6987, 0xC3, "AMD Radeon 540X"),
    (0x6987, 0xC7, "AMD Radeon 540"),
    (0x6995, 0x00, "AMD Radeon Pro WX 2100"),
    (0x6997, 0x00, "AMD Radeon Pro WX 2100"),
    (0x699F, 0x81, "AMD Embedded Radeon E9170"),
    (0x699F, 0xC0, "AMD Radeon 500"),
    (0x699F, 0xC1, "AMD Radeon 540"),
    (0x699F, 0xC3, "AMD Radeon 500"),
    (0x699F, 0xC7, "AMD Radeon RX550/550"),
    (0x699F, 0xC9, "AMD Radeon 540"),
    (0x694C, 0xC0, "AMD Radeon RX Vega M GH"),
    (0x694E, 0xC0, "AMD Radeon RX Vega M GL"),
    (0x6860, 0x00, "AMD Radeon Instinct MI25"),
    (0x6860, 0x01, "AMD Radeon Instinct MI25"),
    (0x6860, 0x02, "AMD Radeon Instinct MI25"),
    (0x6860, 0x03, "AMD Radeon Pro V340"),
    (0x6860, 0x04, "AMD Radeon Instinct MI25x2"),
    (0x6860, 0x06, "AMD Radeon Instinct MI25"),
    (0x6860, 0x07, "AMD Radeon Pro V320"),
    (0x6861, 0x00, "AMD Radeon Pro WX 9100"),
    (0x6862, 0x00, "AMD Radeon Pro SSG"),
    (0x6863, 0x00, "AMD Radeon Vega Frontier Edition"),
    (0x6864, 0x03, "AMD Radeon Pro V340"),
    (0x6864, 0x04, "AMD Instinct MI25x2"),
    (0x6864, 0x05, "AMD Radeon Pro V340"),
    (0x6867, 0x00, "AMD Radeon Pro Vega 56"),
    (0x6868, 0x00, "AMD Radeon Pro WX 8200"),
    (0x686C, 0x00, "AMD Radeon Instinct MI25 MxGPU"),
    (0x686C, 0x01, "AMD Radeon Instinct MI25 MxGPU"),
    (0x686C, 0x02, "AMD Radeon Instinct MI25 MxGPU"),
    (0x686C, 0x03, "AMD Radeon Pro V340 MxGPU"),
    (0x686C, 0x04, "AMD Radeon Instinct MI25x2 MxGPU"),
    (0x686C, 0x05, "AMD Radeon Pro V340 MxGPU"),
    (0x686C, 0x06, "AMD Radeon Instinct MI25 MxGPU"),
    (0x687F, 0x01, "AMD Radeon RX Vega"),
    (0x687F, 0xC0, "AMD Radeon RX Vega"),
    (0x687F, 0xC1, "AMD Radeon RX Vega"),
    (0x687F, 0xC3, "AMD Radeon RX Vega"),
    (0x687F, 0xC7, "AMD Radeon RX Vega"),
    (0x15DD, 0x00, "AMD 15DD"),
    (0x15DD, 0x81, "AMD Radeon Vega 11"),
    (0x15DD, 0x82, "AMD Radeon Vega 8"),
    (0x15DD, 0x83, "AMD Radeon Vega 8"),
    (0x15DD, 0x84, "AMD Radeon Vega 6"),
    (0x15DD, 0x85, "AMD Radeon Vega 3"),
    (0x15DD, 0x86, "AMD Radeon Vega 11"),
    (0x15DD, 0x87, "AMD 15DD"),
    (0x15DD, 0x88, "AMD Radeon Vega 8"),
    (0x15DD, 0xC1, "AMD Radeon RX Vega 11"),
    (0x15DD, 0xC2, "AMD Radeon Vega 8"),
    (0x15DD, 0xC3, "AMD Radeon RX Vega 10"),
    (0x15DD, 0xC4, "AMD Radeon Vega 8"),
    (0x15DD, 0xC5, "AMD Radeon Vega 3"),
    (0x15DD, 0xC6, "AMD Radeon RX Vega 11"),
    (0x15DD, 0xC7, "AMD 15DD"),
    (0x15DD, 0xC8, "AMD Radeon Vega 8"),
    (0x15DD, 0xC9, "AMD Radeon RX Vega 11"),
    (0x15DD, 0xCA, "AMD Radeon Vega 8"),
    (0x15DD, 0xCB, "AMD Radeon Vega 3"),
    (0x15DD, 0xCC, "AMD Radeon Vega 6"),
    (0x15DD, 0xCD, "AMD 15DD"),
    (0x15DD, 0xCE, "AMD Radeon Vega 3"),
    (0x15DD, 0xCF, "AMD Radeon Vega 3"),
    (0x15DD, 0xD0, "AMD Radeon Vega 10"),
    (0x15DD, 0xD1, "AMD Radeon Vega 8"),
    (0x15DD, 0xD2, "AMD 15DD"),
    (0x15DD, 0xD3, "AMD Radeon Vega 11"),
    (0x15DD, 0xD4, "AMD 15DD"),
    (0x15DD, 0xD5, "AMD Radeon Vega 8"),
    (0x15DD, 0xD6, "AMD Radeon Vega 11"),
    (0x15DD, 0xD7, "AMD Radeon Vega 8"),
    (0x15DD, 0xD8, "AMD Radeon Vega 3"),
    (0x15DD, 0xD9, "AMD Radeon Vega 6"),
    (0x15DD, 0xE1, "AMD Radeon Vega 3"),
    (0x15DD, 0xE2, "AMD Radeon Vega 3"),
    (0x15D8, 0x00, "AMD Radeon RX Vega 8 WS"),
    (0x15D8, 0x91, "AMD Radeon Vega 3"),
    (0x15D8, 0x92, "AMD Radeon Vega 3"),
    (0x15D8, 0x93, "AMD Radeon Vega 1"),
    (0x15D8, 0xA1, "AMD Radeon RX Vega 10"),
    (0x15D8, 0xA2, "AMD Radeon Vega 8"),
    (0x15D8, 0xA3, "AMD Radeon Vega 6"),
    (0x15D8, 0xA4, "AMD Radeon Vega 3"),
    (0x15D8, 0xB1, "AMD Radeon Vega 10"),
    (0x15D8, 0xB2, "AMD Radeon Vega 8"),
    (0x15D8, 0xB3, "AMD Radeon Vega 6"),
    (0x15D8, 0xB4, "AMD Radeon Vega 3"),
    (0x15D8, 0xC1, "AMD Radeon RX Vega 10"),
    (0x15D8, 0xC2, "AMD Radeon Vega 8"),
    (0x15D8, 0xC3, "AMD Radeon Vega 6"),
    (0x15D8, 0xC4, "AMD Radeon Vega 3"),
    (0x15D8, 0xC5, "AMD Radeon Vega 3"),
    (0x15D8, 0xC8, "AMD Radeon RX Vega 11"),
    (0x15D8, 0xC9, "AMD Radeon Vega 8"),
    (0x15D8, 0xCA, "AMD Radeon RX Vega 11"),
    (0x15D8, 0xCB, "AMD Radeon Vega 8"),
    (0x15D8, 0xCC, "AMD Radeon Vega 3"),
    (0x15D8, 0xCE, "AMD Radeon Vega 3"),
    (0x15D8, 0xCF, "AMD Radeon Vega 3"),
    (0x15D8, 0xD1, "AMD Radeon Vega 10"),
    (0x15D8, 0xD2, "AMD Radeon Vega 8"),
    (0x15D8, 0xD3, "AMD Radeon Vega 6"),
    (0x15D8, 0xD4, "AMD Radeon Vega 3"),
    (0x15D8, 0xD8, "AMD Radeon Vega 11"),
    (0x15D8, 0xD9, "AMD Radeon Vega 8"),
    (0x15D8, 0xDA, "AMD Radeon Vega 11"),
    (0x15D8, 0xDB, "AMD Radeon Vega 3"),
    (0x15D8, 0xDC, "AMD Radeon Vega 3"),
    (0x15D8, 0xDD, "AMD Radeon Vega 3"),
    (0x15D8, 0xDE, "AMD Radeon Vega 3"),
    (0x15D8, 0xDF, "AMD Radeon Vega 3"),
    (0x15D8, 0xE1, "AMD Radeon RX Vega 11"),
    (0x15D8, 0xE2, "AMD Radeon Vega 9"),
    (0x15D8, 0xE3, "AMD Radeon Vega 3"),
    (0x15D8, 0xE4, "AMD Radeon Vega 3"),
    (0x69AF, 0xC0, "AMD Radeon Pro Vega 20"),
    (0x69AF, 0xC7, "AMD Radeon Pro Vega 16"),
    (0x69AF, 0xD7, "AMD Radeon RX Vega 16"),
    (0x66AF, 0xC1, "AMD Radeon VII"),
    (0x66A1, 0x06, "AMD Radeon Pro VII"),
    (0x740C, 0x01, "AMD Instinct MI250X"),
    (0x740F, 0x02, "AMD Instinct MI210"),
    (0x74A1, 0x00, "AMD Instinct MI300X"),
    (0x74A1, 0x01, "AMD Instinct MI300A"),
    (0x7310, 0x00, "AMD Radeon Pro W5700X"),
    (0x7312, 0x00, "AMD Radeon Pro W5700"),
    (0x7319, 0x40, "AMD Radeon Pro 5700 XT"),
    (0x731E, 0xC7, "AMD Radeon RX 5700B"),
    (0x731F, 0xC0, "AMD Radeon RX 5700 XT 50th Anniversary"),
    (0x731F, 0xC1, "AMD Radeon RX 5700 XT"),
    (0x731F, 0xC2, "AMD Radeon RX 5600M"),
    (0x731F, 0xC3, "AMD Radeon RX 5700M"),
    (0x731F, 0xC4, "AMD Radeon RX 5700"),
    (0x731F, 0xC5, "AMD Radeon RX 5700 XT"),
    (0x731F, 0xCA, "AMD Radeon RX 5600 XT"),
    (0x731F, 0xCB, "AMD Radeon RX 5600"),
    (0x7360, 0x41, "AMD Radeon Pro 5600M"),
    (0x7360, 0xC3, "AMD Radeon Pro V520"),
    (0x7362, 0xC3, "AMD Radeon Pro V520 MxGPU"),
    (0x7340, 0x00, "AMD Radeon Pro W5500X"),
    (0x7340, 0x41, "AMD Radeon Pro 5500 XT"),
    (0x7340, 0x47, "AMD Radeon Pro 5300"),
    (0x7340, 0xC1, "AMD Radeon RX 5500M"),
    (0x7340, 0xC3, "AMD Radeon RX 5300M"),
    (0x7340, 0xC5, "AMD Radeon RX 5500 XT"),
    (0x7340, 0xC7, "AMD Radeon RX 5500"),
    (0x7340, 0xCF, "AMD Radeon RX 5300"),
    (0x7341, 0x00, "AMD Radeon Pro W5500"),
    (0x7347, 0x00, "AMD Radeon Pro W5500M"),
    (0x734F, 0x00, "AMD Radeon Pro W5300M"),
    (0x73A5, 0xC0, "AMD Radeon RX 6950 XT"),
    (0x73AF, 0xC0, "AMD Radeon RX 6900 XT"),
    (0x73BF, 0xC0, "AMD Radeon RX 6900 XT"),
    (0x73BF, 0xC1, "AMD Radeon RX 6800 XT"),
    (0x73BF, 0xC3, "AMD Radeon RX 6800"),
    (0x73A1, 0x00, "AMD Radeon Pro V620"),
    (0x73A3, 0x00, "AMD Radeon Pro W6800"),
    (0x73DF, 0xC0, "AMD Radeon RX 6750 XT"),
    (0x73DF, 0xC1, "AMD Radeon RX 6700 XT"),
    (0x73DF, 0xC5, "AMD Radeon RX 6700 XT"),
    (0x73DF, 0xDF, "AMD Radeon RX 6700"),
    (0x73DF, 0xC2, "AMD Radeon RX 6800M"),
    (0x73DF, 0xC3, "AMD Radeon RX 6800M"),
    (0x73DF, 0xCF, "AMD Radeon RX 6700M"),
    (0x73DF, 0xFF, "AMD Radeon RX 6700"),
    (0x73EF, 0xC0, "AMD Radeon RX 6800S"),
    (0x73EF, 0xC1, "AMD Radeon RX 6650 XT"),
    (0x73EF, 0xC2, "AMD Radeon RX 6700S"),
    (0x73EF, 0xC3, "AMD Radeon RX 6650M"),
    (0x73EF, 0xC4, "AMD Radeon RX 6650M XT"),
    (0x73FF, 0xC1, "AMD Radeon RX 6600 XT"),
    (0x73FF, 0xC7, "AMD Radeon RX 6600"),
    (0x73FF, 0xC3, "AMD Radeon RX 6600M"),
    (0x73FF, 0xCB, "AMD Radeon RX 6600S"),
    (0x73E1, 0x00, "AMD Radeon Pro W6600M"),
    (0x73E3, 0x00, "AMD Radeon Pro W6600"),
    (0x7422, 0x00, "AMD Radeon Pro W6400"),
    (0x743F, 0xC1, "AMD Radeon RX 6500 XT"),
    (0x743F, 0xC7, "AMD Radeon RX 6400"),
    (0x743F, 0xD7, "AMD Radeon RX 6400"),
    (0x7421, 0x00, "AMD Radeon Pro W6500M"),
    (0x7423, 0x00, "AMD Radeon Pro W6300M"),
    (0x7423, 0x01, "AMD Radeon Pro W6300"),
    (0x743F, 0xC3, "AMD Radeon RX 6500M"),
    (0x743F, 0xCF, "AMD Radeon RX 6300M"),
    (0x743F, 0xC8, "AMD Radeon RX 6550M"),
    (0x743F, 0xCC, "AMD Radeon 6550S"),
    (0x743F, 0xCE, "AMD Radeon RX 6450M"),
    (0x743F, 0xD3, "AMD Radeon RX 6550M"),
    (0x744C, 0xC8, "AMD Radeon RX 7900 XTX"),
    (0x744C, 0xCC, "AMD Radeon RX 7900 XT"),
    (0x7448, 0x00, "AMD Radeon Pro W7900"),
    (0x745E, 0xCC, "AMD Radeon Pro W7800"),
    (0x747E, 0xC8, "AMD Radeon RX 7800 XT"),
    (0x747E, 0xFF, "AMD Radeon RX 7700 XT"),
    (0x747E, 0xD8, "AMD Radeon RX 7800M"),
    (0x7480, 0xC0, "AMD Radeon RX 7600 XT"),
    (0x7480, 0xCF, "AMD Radeon RX 7600"),
    (0x7480, 0xC1, "AMD Radeon RX 7700S"),
    (0x7480, 0xC3, "AMD Radeon RX 7600S"),
    (0x7480, 0xC7, "AMD Radeon RX 7600M XT"),
    (0x7483, 0xCF, "AMD Radeon RX 7600M"),
    (0x7480, 0x00, "AMD Radeon Pro W7600"),
    (0x7489, 0x00, "AMD Radeon Pro W7500"),
    (0x15BF, 0x00, "AMD Radeon 780M"),
    (0x15BF, 0x01, "AMD Radeon 760M"),
    (0x15BF, 0x02, "AMD Radeon 780M"),
    (0x15BF, 0x03, "AMD Radeon 760M"),
    (0x15BF, 0xC1, "AMD Radeon 780M"),
    (0x15BF, 0xC2, "AMD Radeon 780M"),
    (0x15BF, 0xC3, "AMD Radeon 760M"),
    (0x15BF, 0xC4, "AMD Radeon 780M"),
    (0x15BF, 0xC5, "AMD Radeon 740M"),
    (0x15BF, 0xC6, "AMD Radeon 780M"),
    (0x15BF, 0xC7, "AMD Radeon 780M"),
    (0x15BF, 0xC8, "AMD Radeon 760M"),
    (0x15BF, 0xC9, "AMD Radeon 780M"),
    (0x15BF, 0xCA, "AMD Radeon 740M"),
    (0x15BF, 0xCB, "AMD Radeon 760M"),
    (0x15BF, 0xCC, "AMD Radeon 740M"),
    (0x15BF, 0xCD, "AMD Radeon 760M"),
    (0x15BF, 0xCF, "AMD Radeon 780M"),
    (0x15BF, 0xD0, "AMD Radeon 780M"),
    (0x15BF, 0xD1, "AMD Radeon 780M"),
    (0x15BF, 0xD2, "AMD Radeon 780M"),
    (0x15BF, 0xD3, "AMD Radeon 780M"),
    (0x15BF, 0xD4, "AMD Radeon 780M"),
    (0x15BF, 0xD5, "AMD Radeon 760M"),
    (0x15BF, 0xD6, "AMD Radeon 760M"),
    (0x15BF, 0xD7, "AMD Radeon 780M"),
    (0x15BF, 0xD8, "AMD Radeon 740M"),
    (0x15BF, 0xD9, "AMD Radeon 780M"),
    (0x15BF, 0xDA, "AMD Radeon 780M"),
    (0x15BF, 0xDB, "AMD Radeon 760M"),
    (0x15BF, 0xDC, "AMD Radeon 760M"),
    (0x15BF, 0xDD, "AMD Radeon 780M"),
    (0x15BF, 0xDE, "AMD Radeon 740M"),
    (0x15BF, 0xDF, "AMD Radeon 760M"),
    (0x15BF, 0xF0, "AMD Radeon 760M"),
    (0x1900, 0x01, "AMD Radeon 780M"),
    (0x1900, 0x02, "AMD Radeon 760M"),
    (0x1900, 0x03, "AMD Radeon 780M"),
    (0x1900, 0x04, "AMD Radeon 760M"),
    (0x1900, 0x05, "AMD Radeon 780M"),
    (0x1900, 0x06, "AMD Radeon 780M"),
    (0x1900, 0x07, "AMD Radeon 760M"),
    (0x1900, 0xB0, "AMD Radeon 780M"),
    (0x1900, 0xB1, "AMD Radeon 780M"),
    (0x1900, 0xB2, "AMD Radeon 780M"),
    (0x1900, 0xB3, "AMD Radeon 780M"),
    (0x1900, 0xB4, "AMD Radeon 780M"),
    (0x1900, 0xB5, "AMD Radeon 780M"),
    (0x1900, 0xB6, "AMD Radeon 780M"),
    (0x1900, 0xB7, "AMD Radeon 760M"),
    (0x1900, 0xB8, "AMD Radeon 760M"),
    (0x1900, 0xB9, "AMD Radeon 780M"),
    (0x1900, 0xC0, "AMD Radeon 780M"),
    (0x1900, 0xC1, "AMD Radeon 760M"),
    (0x1900, 0xC2, "AMD Radeon 780M"),
    (0x1900, 0xC3, "AMD Radeon 760M"),
    (0x1900, 0xC4, "AMD Radeon 780M"),
    (0x1900, 0xC5, "AMD Radeon 780M"),
    (0x1900, 0xC6, "AMD Radeon 760M"),
    (0x1900, 0xC7, "AMD Radeon 780M"),
    (0x1900, 0xC8, "AMD Radeon 760M"),
    (0x1900, 0xC9, "AMD Radeon 780M"),
    (0x1900, 0xCA, "AMD Radeon 760M"),
    (0x1900, 0xCB, "AMD Radeon 780M"),
    (0x1900, 0xCC, "AMD Radeon 780M"),
    (0x1900, 0xCD, "AMD Radeon 760M"),
    (0x1900, 0xCE, "AMD Radeon 780M"),
    (0x1900, 0xCF, "AMD Radeon 760M"),
    (0x1900, 0xD0, "AMD Radeon 780M"),
    (0x1900, 0xD1, "AMD Radeon 760M"),
    (0x1900, 0xD2, "AMD Radeon 780M"),
    (0x1900, 0xD3, "AMD Radeon 760M"),
    (0x1900, 0xD4, "AMD Radeon 780M"),
    (0x1900, 0xD5, "AMD Radeon 780M"),
    (0x1900, 0xD6, "AMD Radeon 760M"),
    (0x1900, 0xD7, "AMD Radeon 780M"),
    (0x1900, 0xD8, "AMD Radeon 760M"),
    (0x1900, 0xD9, "AMD Radeon 780M"),
    (0x1900, 0xDA, "AMD Radeon 760M"),
    (0x1900, 0xDB, "AMD Radeon 780M"),
    (0x1900, 0xDC, "AMD Radeon 780M"),
    (0x1900, 0xDD, "AMD Radeon 760M"),
    (0x1900, 0xDE, "AMD Radeon 780M"),
    (0x1900, 0xDF, "AMD Radeon 760M"),
    (0x1900, 0xF0, "AMD Radeon 780M"),
    (0x1900, 0xF1, "AMD Radeon 780M"),
    (0x1900, 0xF2, "AMD Radeon 780M"),
    (0x1901, 0xC8, "AMD Radeon 740M"),
    (0x1901, 0xC9, "AMD Radeon 740M"),
    (0x1901, 0xD5, "AMD Radeon 740M"),
    (0x1901, 0xD6, "AMD Radeon 740M"),
    (0x1901, 0xD7, "AMD Radeon 740M"),
    (0x1901, 0xD8, "AMD Radeon 740M"),
    (0x15C8, 0xC1, "AMD Radeon 740M"),
    (0x15C8, 0xC2, "AMD Radeon 740M"),
    (0x15C8, 0xC3, "AMD Radeon 740M"),
    (0x15C8, 0xC4, "AMD Radeon 740M"),
    (0x15C8, 0xD1, "AMD Radeon 740M"),
    (0x15C8, 0xD2, "AMD Radeon 740M"),
    (0x15C8, 0xD3, "AMD Radeon 740M"),
    (0x15C8, 0xD4, "AMD Radeon 740M"),
    (0x1901, 0xC1, "AMD Radeon 740M"),
    (0x1901, 0xC2, "AMD Radeon 740M"),
    (0x1901, 0xC3, "AMD Radeon 740M"),
    (0x1901, 0xC6, "AMD Radeon 740M"),
    (0x1901, 0xC7, "AMD Radeon 740M"),
    (0x1901, 0xD1, "AMD Radeon 740M"),
    (0x1901, 0xD2, "AMD Radeon 740M"),
    (0x1901, 0xD3, "AMD Radeon 740M"),
    (0x1901, 0xD4, "AMD Radeon 740M"),
    (0x150E, 0xC1, "AMD Radeon 890M"),
    (0x150E, 0xC4, "AMD Radeon 890M"),
    (0x150E, 0xC5, "AMD Radeon 890M"),
    (0x150E, 0xC6, "AMD Radeon 890M"),
    (0x150E, 0xD1, "AMD Radeon 890M"),
    (0x150E, 0xD2, "AMD Radeon 890M"),
    (0x150E, 0xD3, "AMD Radeon 890M"),
    (0x74A9, 0x00, "AMD Instinct MI300XHF"),
    (0x73AE, 0x00, "AMD Radeon Pro V620 MxGPU"),
    (0x73CE, 0xFF, "AMD Radeon V520 MxGPU"),
    (0x7449, 0x00, "AMD Radeon Pro W7800 48GB"),
    (0x744A, 0x00, "AMD Radeon Pro W7900"),
    (0x7480, 0xC2, "AMD Radeon RX 7650 GRE"),
    (0x7481, 0xC7, "AMD Radeon RX 7600"),
    (0x1900, 0xBA, "AMD Radeon 780M"),
    (0x1900, 0xBB, "AMD Radeon 780M"),
    (0x1901, 0xCA, "AMD Radeon 740M"),
    (0x1586, 0xC1, "AMD Radeon 8060S"),
    (0x1586, 0xC2, "AMD Radeon 8050S"),
    (0x1586, 0xC4, "AMD Radeon 8050S"),
    (0x1586, 0xD1, "AMD Radeon 8060S"),
    (0x1586, 0xD2, "AMD Radeon 8050S"),
    (0x1586, 0xD4, "AMD Radeon 8050S"),
    (0x1586, 0xD5, "AMD Radeon 8040S"),
    (0x1114, 0xC2, "AMD Radeon 860M"),
    (0x1114, 0xC3, "AMD Radeon 840M"),
    (0x1114, 0xD2, "AMD Radeon 860M"),
    (0x1114, 0xD3, "AMD Radeon 840M"),
    (0x7550, 0xC0, "AMD Radeon RX 9070 XT"),
    (0x7550, 0xC3, "AMD Radeon RX 9070"),
    (0x75A0, 0x00, "AMD Instinct MI355X"),
    (0x75A1, 0x00, "AMD Instinct MI355X"),
    (0x150E, 0xE1, "AMD Radeon 890M"),
    (0x150E, 0xE3, "AMD Radeon 890M"),
    (0x150E, 0xE4, "AMD Radeon 890M"),
    (0x150E, 0xF1, "AMD Radeon 890M"),
    (0x150E, 0xF3, "AMD Radeon 890M"),
    (0x1114, 0xE2, "AMD Radeon 860M"),
    (0x1114, 0xE4, "AMD Radeon 860M"),
    (0x1114, 0xE5, "AMD Radeon 840M"),
    (0x1114, 0xE9, "AMD Radeon 860M"),
    (0x1114, 0xEA, "AMD Radeon 840M"),
    (0x1114, 0xED, "AMD Radeon 860M"),
    (0x1114, 0xEE, "AMD Radeon 840M"),
    (0x1114, 0xF2, "AMD Radeon 860M"),
    (0x1114, 0xF3, "AMD Radeon 840M"),
    (0x1114, 0xF9, "AMD Radeon 860M"),
    (0x1114, 0xFA, "AMD Radeon 840M"),
    (0x1114, 0xFC, "AMD Radeon 860M"),
    (0x1114, 0xFD, "AMD Radeon 840M"),
    (0x1902, 0xC1, "AMD Radeon 840M"),
    (0x1902, 0xC2, "AMD Radeon 820M"),
    (0x1902, 0xC3, "AMD Radeon 840M"),
    (0x1902, 0xC9, "AMD Radeon 820M"),
    (0x1902, 0xCA, "AMD Radeon 840M"),
    (0x1902, 0xD1, "AMD Radeon 840M"),
    (0x1902, 0xD3, "AMD Radeon 840M"),
    (0x7551, 0xC0, "AMD Radeon AI R9700"),
    (0x7551, 0xC8, "AMD Radeon AI R9600D"),
    (0x73DF, 0xD5, "AMD Radeon 6750 GRE 12GB"),
    (0x73DF, 0xE5, "AMD Radeon 6750 GRE 12GB"),
    (0x73FF, 0xDF, "AMD Radeon 6750 GRE 10GB"),
    (0x73FF, 0xEF, "AMD Radeon 6600M"),
    (0x13C0, 0xD8, "AMD Radeon 610M"),
    (0x13C0, 0xD9, "AMD Radeon 610M"),
    (0x13C0, 0xDA, "AMD Radeon 610M"),
    (0x13C0, 0xDB, "AMD Radeon 610M"),
    (0x13C0, 0xDC, "AMD Radeon 610M"),
    (0x13C0, 0xDD, "AMD Radeon 610M"),
    (0x13C0, 0xDE, "AMD Radeon 610M"),
    (0x13C0, 0xDF, "AMD Radeon 610M"),
    (0x164E, 0xD8, "AMD Radeon 610M"),
    (0x164E, 0xD9, "AMD Radeon 610M"),
    (0x164E, 0xDA, "AMD Radeon 610M"),
    (0x164E, 0xDB, "AMD Radeon 610M"),
    (0x164E, 0xDC, "AMD Radeon 610M"),
    (0x164E, 0xDD, "AMD Radeon 610M"),
    (0x164E, 0xDE, "AMD Radeon 610M"),
    (0x744C, 0xCE, "AMD Radeon 7900 GRE"),
    (0x744C, 0xCF, "AMD Radeon 7900M"),
    (0x744B, 0x00, "AMD Radeon Pro W7900D"),
    (0x747E, 0xDB, "AMD Radeon 7700"),
    (0x7460, 0x00, "AMD Radeon Pro V710"),
    (0x7461, 0x00, "AMD Radeon Pro V710"),
    (0x7470, 0x00, "AMD Radeon Pro W7700"),
    (0x7499, 0xC0, "AMD Radeon 7400"),
    (0x7499, 0x00, "AMD Radeon Pro W7400"),
    (0x15BF, 0x05, "AMD Radeon 760M"),
    (0x15BF, 0x06, "AMD Radeon 780M"),
    (0x15BF, 0x07, "AMD Radeon 740M"),
    (0x15BF, 0x08, "AMD Radeon 740M"),
    (0x15BF, 0xCE, "AMD Radeon 740M"),
    (0x15C8, 0xC5, "AMD Radeon 740M"),
    (0x15C8, 0xC6, "AMD Radeon 740M"),
    (0x15C8, 0xC7, "AMD Radeon 740M"),
    (0x15C8, 0xC8, "AMD Radeon 740M"),
    (0x15C8, 0xD5, "AMD Radeon 740M"),
    (0x15C8, 0xD6, "AMD Radeon 740M"),
    (0x15C8, 0xD7, "AMD Radeon 740M"),
    (0x15C8, 0xD8, "AMD Radeon 740M"),
    (0x150E, 0xC7, "AMD Radeon 890M"),
    (0x1586, 0xC3, "AMD Radeon 8060S"),
    (0x1586, 0xC6, "AMD Radeon 8060S"),
    (0x1902, 0xC0, "AMD Radeon 840M"),
    (0x1902, 0xC6, "AMD Radeon 820M"),
    (0x1902, 0xC7, "AMD Radeon 840M"),
    (0x1902, 0xC8, "AMD Radeon 840M"),
    (0x1902, 0xD7, "AMD Radeon 840M"),
    (0x1902, 0xD8, "AMD Radeon 840M"),
    (0x7590, 0xC0, "AMD Radeon 9060 XT"),
    (0x7590, 0xC7, "AMD Radeon 9060"),
    (0x7550, 0xC2, "AMD Radeon 9070 GRE"),
];

//! Uses the battery crate.
//!
//! Covers battery usage for:
//! - Linux 2.6.39+
//! - MacOS 10.10+
//! - iOS
//! - Windows 7+
//! - FreeBSD
//! - DragonFlyBSD
//!
//! For more information, refer to the [starship_battery](https://github.com/starship/rust-battery) repo/docs.

use starship_battery::{
    Battery, Manager, State,
    units::{power::watt, ratio::percent, time::second},
};

/// Battery state.
#[derive(Debug, Clone)]
pub enum BatteryState {
    Charging {
        /// Time to full in seconds.
        time_to_full: Option<u32>,
    },
    Discharging {
        /// Time to empty in seconds.
        time_to_empty: Option<u32>,
    },
    Empty,
    Full,
    Unknown,
}

impl BatteryState {
    /// Return the string representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            BatteryState::Charging { .. } => "Charging",
            BatteryState::Discharging { .. } => "Discharging",
            BatteryState::Empty => "Empty",
            BatteryState::Full => "Full",
            BatteryState::Unknown => "Unknown",
        }
    }
}

#[derive(Debug, Clone)]
pub struct BatteryData {
    /// Current charge percent.
    pub charge_percent: f64,
    /// Power consumption, in watts.
    pub power_consumption: f64,
    /// Reported battery health.
    pub health_percent: f64,
    /// The current battery "state" (e.g. is it full, charging, etc.).
    pub state: BatteryState,
}

impl BatteryData {
    pub fn watt_consumption(&self) -> String {
        format!("{:.2}W", self.power_consumption)
    }

    pub fn health(&self) -> String {
        format!("{:.2}%", self.health_percent)
    }
}

pub fn refresh_batteries(manager: &Manager, batteries: &mut [Battery]) -> Vec<BatteryData> {
    batteries
        .iter_mut()
        .filter_map(|battery| {
            if manager.refresh(battery).is_ok() {
                Some(BatteryData {
                    charge_percent: f64::from(battery.state_of_charge().get::<percent>()),
                    power_consumption: f64::from(battery.energy_rate().get::<watt>()),
                    health_percent: f64::from(battery.state_of_health().get::<percent>()),
                    state: match battery.state() {
                        State::Unknown => BatteryState::Unknown,
                        State::Charging => BatteryState::Charging {
                            time_to_full: {
                                let optional_time = battery.time_to_full();
                                optional_time.map(|time| f64::from(time.get::<second>()) as u32)
                            },
                        },
                        State::Discharging => BatteryState::Discharging {
                            time_to_empty: {
                                let optional_time = battery.time_to_empty();
                                optional_time.map(|time| f64::from(time.get::<second>()) as u32)
                            },
                        },
                        State::Empty => BatteryState::Empty,
                        State::Full => BatteryState::Full,
                    },
                })
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
}

//! Data collection for CPU usage and load average.

pub mod sysinfo;
pub use self::sysinfo::*;

pub type LoadAvgHarvest = [f32; 3];

#[derive(Debug, Clone, Copy)]
pub enum CpuDataType {
    Avg,
    Cpu(usize),
}

#[derive(Debug, Clone)]
pub struct CpuData {
    pub data_type: CpuDataType,
    pub usage: f32,
}

pub type CpuHarvest = Vec<CpuData>;

//! CPU stats through sysinfo.
//! Supports FreeBSD.

use sysinfo::System;

use super::{CpuData, CpuDataType, CpuHarvest};
use crate::collection::error::CollectionResult;

pub fn get_cpu_data_list(sys: &System, show_average_cpu: bool) -> CollectionResult<CpuHarvest> {
    let mut cpus = vec![];

    if show_average_cpu {
        cpus.push(CpuData {
            data_type: CpuDataType::Avg,
            usage: sys.global_cpu_usage(),
        })
    }

    cpus.extend(
        sys.cpus()
            .iter()
            .enumerate()
            .map(|(i, cpu)| CpuData {
                data_type: CpuDataType::Cpu(i),
                usage: cpu.cpu_usage(),
            })
            .collect::<Vec<_>>(),
    );

    Ok(cpus)
}

#[cfg(unix)]
pub(crate) fn get_load_avg() -> crate::collection::cpu::LoadAvgHarvest {
    // The API for sysinfo apparently wants you to call it like this, rather than
    // using a &System.
    let sysinfo::LoadAvg { one, five, fifteen } = sysinfo::System::load_average();

    [one as f32, five as f32, fifteen as f32]
}

//! Data collection about disks (e.g. I/O, usage, space).

cfg_if! {
    if #[cfg(target_os = "freebsd")] {
        mod freebsd;
        #[cfg(feature = "zfs")]
        mod io_counters;
        #[cfg(feature = "zfs")]
        mod zfs_io_counters;
        #[cfg(feature = "zfs")]
        pub use io_counters::IoCounters;
        pub(crate) use self::freebsd::*;
    } else if #[cfg(target_os = "windows")] {
        mod windows;
        pub(crate) use self::windows::*;
    } else if #[cfg(target_os = "linux")] {
        mod unix;
        #[cfg(feature = "zfs")]
        mod zfs_io_counters;
        pub(crate) use self::unix::*;
    } else if #[cfg(target_os = "macos")] {
        mod unix;
        pub(crate) use self::unix::*;
    } else {
        mod other;
        pub(crate) use self::other::*;
    }
}

use cfg_if::cfg_if;
use rustc_hash::FxHashMap as HashMap;

use crate::app::filter::Filter;

#[derive(Clone, Debug, Default)]
pub struct DiskHarvest {
    pub name: String,
    pub mount_point: String,

    /// Windows also contains an additional volume name field.
    #[cfg(target_os = "windows")]
    pub volume_name: Option<String>,

    // TODO: Maybe unify all these?
    pub free_space: Option<u64>,
    pub used_space: Option<u64>,
    pub total_space: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct IoData {
    pub read_bytes: u64,
    pub write_bytes: u64,
}

pub type IoHarvest = HashMap<String, Option<IoData>>;

cfg_if! {
    if #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))] {
        mod io_counters;
        pub use io_counters::IoCounters;

        /// Returns the I/O usage of certain mount points.
        pub fn get_io_usage() -> anyhow::Result<IoHarvest> {
            let mut io_hash: HashMap<String, Option<IoData>> = HashMap::default();

            // TODO: Maybe rewrite this to not do a result of vec of result...
            for io in io_stats()?.into_iter() {
                let mount_point = io.device_name().to_string_lossy();

                io_hash.insert(
                    mount_point.to_string(),
                    Some(IoData {
                        read_bytes: io.read_bytes(),
                        write_bytes: io.write_bytes(),
                    }),
                );
            }

            Ok(io_hash)
        }
    } else if #[cfg(not(target_os = "freebsd"))] {
        pub fn get_io_usage() -> anyhow::Result<IoHarvest> {
            anyhow::bail!("Unsupported OS");
        }
    }
}

/// Whether to keep the current disk entry given the filters, disk name, and
/// disk mount. Precedence ordering in the case where name and mount filters
/// disagree, "allow" takes precedence over "deny".
///
/// For implementation, we do this as follows:
///
/// 1. Is the entry allowed through any filter? That is, does it match an entry
///    in a filter where `is_list_ignored` is `false`? If so, we always keep
///    this entry.
/// 2. Is the entry denied through any filter? That is, does it match an entry
///    in a filter where `is_list_ignored` is `true`? If so, we always deny this
///    entry.
/// 3. Anything else is allowed.
pub fn keep_disk_entry(
    disk_name: &str, mount_point: &str, disk_filter: &Option<Filter>, mount_filter: &Option<Filter>,
) -> bool {
    match (disk_filter, mount_filter) {
        (Some(d), Some(m)) => match (d.ignore_matches(), m.ignore_matches()) {
            (true, true) => !(d.has_match(disk_name) || m.has_match(mount_point)),
            (true, false) => {
                if m.has_match(mount_point) {
                    true
                } else {
                    d.should_keep(disk_name)
                }
            }
            (false, true) => {
                if d.has_match(disk_name) {
                    true
                } else {
                    m.should_keep(mount_point)
                }
            }
            (false, false) => d.has_match(disk_name) || m.has_match(mount_point),
        },
        (Some(d), None) => d.should_keep(disk_name),
        (None, Some(m)) => m.should_keep(mount_point),
        (None, None) => true,
    }
}

#[cfg(test)]
mod test {
    use regex::Regex;

    use super::keep_disk_entry;
    use crate::app::filter::Filter;

    fn run_filter(disk_filter: &Option<Filter>, mount_filter: &Option<Filter>) -> Vec<usize> {
        let targets = [
            ("/dev/nvme0n1p1", "/boot"),
            ("/dev/nvme0n1p2", "/"),
            ("/dev/nvme0n1p3", "/home"),
            ("/dev/sda1", "/mnt/test"),
            ("/dev/sda2", "/mnt/boot"),
        ];

        targets
            .into_iter()
            .enumerate()
            .filter_map(|(itx, (name, mount))| {
                if keep_disk_entry(name, mount, disk_filter, mount_filter) {
                    Some(itx)
                } else {
                    None
                }
            })
            .collect()
    }

    #[test]
    fn test_keeping_disk_entry() {
        let disk_ignore = Some(Filter::new(true, vec![Regex::new("nvme").unwrap()]));
        let disk_keep = Some(Filter::new(false, vec![Regex::new("nvme").unwrap()]));
        let mount_ignore = Some(Filter::new(true, vec![Regex::new("boot").unwrap()]));
        let mount_keep = Some(Filter::new(false, vec![Regex::new("boot").unwrap()]));

        assert_eq!(run_filter(&None, &None), vec![0, 1, 2, 3, 4]);

        assert_eq!(run_filter(&disk_ignore, &None), vec![3, 4]);
        assert_eq!(run_filter(&disk_keep, &None), vec![0, 1, 2]);

        assert_eq!(run_filter(&None, &mount_ignore), vec![1, 2, 3]);
        assert_eq!(run_filter(&None, &mount_keep), vec![0, 4]);

        assert_eq!(run_filter(&disk_ignore, &mount_ignore), vec![3]);
        assert_eq!(run_filter(&disk_keep, &mount_ignore), vec![0, 1, 2, 3]);

        assert_eq!(run_filter(&disk_ignore, &mount_keep), vec![0, 3, 4]);
        assert_eq!(run_filter(&disk_keep, &mount_keep), vec![0, 1, 2, 4]);
    }
}

//! Disk stats for FreeBSD.

use std::io;

use rustc_hash::FxHashMap as HashMap;
use serde::Deserialize;

use super::{DiskHarvest, IoHarvest, keep_disk_entry};
use crate::collection::{DataCollector, deserialize_xo, disks::IoData, error::CollectionResult};

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "kebab-case")]
struct StorageSystemInformation {
    filesystem: Vec<FileSystem>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "kebab-case")]
struct FileSystem {
    name: String,
    total_blocks: u64,
    used_blocks: u64,
    available_blocks: u64,
    mounted_on: String,
}

pub fn get_io_usage() -> CollectionResult<IoHarvest> {
    // TODO: Should this (and other I/O collectors) fail fast? In general, should
    // collection ever fail fast?
    #[cfg_attr(not(feature = "zfs"), expect(unused_mut))]
    let mut io_harvest: HashMap<String, Option<IoData>> =
        get_disk_info().map(|storage_system_information| {
            storage_system_information
                .filesystem
                .into_iter()
                .map(|disk| (disk.name, None))
                .collect()
        })?;

    #[cfg(feature = "zfs")]
    {
        use crate::collection::disks::zfs_io_counters;
        if let Ok(zfs_io) = zfs_io_counters::zfs_io_stats() {
            for io in zfs_io.into_iter() {
                let mount_point = io.device_name().to_string_lossy();
                io_harvest.insert(
                    mount_point.to_string(),
                    Some(IoData {
                        read_bytes: io.read_bytes(),
                        write_bytes: io.write_bytes(),
                    }),
                );
            }
        }
    }
    Ok(io_harvest)
}

pub fn get_disk_usage(collector: &DataCollector) -> CollectionResult<Vec<DiskHarvest>> {
    let disk_filter = &collector.filters.disk_filter;
    let mount_filter = &collector.filters.mount_filter;
    let vec_disks: Vec<DiskHarvest> = get_disk_info().map(|storage_system_information| {
        storage_system_information
            .filesystem
            .into_iter()
            .filter_map(|disk| {
                if keep_disk_entry(&disk.name, &disk.mounted_on, disk_filter, mount_filter) {
                    Some(DiskHarvest {
                        free_space: Some(disk.available_blocks * 1024),
                        used_space: Some(disk.used_blocks * 1024),
                        total_space: Some(disk.total_blocks * 1024),
                        mount_point: disk.mounted_on,
                        name: disk.name,
                    })
                } else {
                    None
                }
            })
            .collect()
    })?;

    Ok(vec_disks)
}

fn get_disk_info() -> io::Result<StorageSystemInformation> {
    // TODO: Ideally we don't have to shell out to a new program.
    let output = std::process::Command::new("df")
        .args(["--libxo", "json", "-k", "-t", "ufs,msdosfs,zfs"])
        .output()?;
    deserialize_xo("storage-system-information", &output.stdout)
}

use std::ffi::OsStr;

#[derive(Debug, Default)]
pub struct IoCounters {
    name: String,
    read_bytes: u64,
    write_bytes: u64,
}

impl IoCounters {
    pub fn new(name: String, read_bytes: u64, write_bytes: u64) -> Self {
        Self {
            name,
            read_bytes,
            write_bytes,
        }
    }

    pub(crate) fn device_name(&self) -> &OsStr {
        OsStr::new(&self.name)
    }

    pub(crate) fn read_bytes(&self) -> u64 {
        self.read_bytes
    }

    pub(crate) fn write_bytes(&self) -> u64 {
        self.write_bytes
    }
}

//! Fallback disk info using sysinfo.

use super::{DiskHarvest, keep_disk_entry};
use crate::collection::DataCollector;

pub(crate) fn get_disk_usage(collector: &DataCollector) -> anyhow::Result<Vec<DiskHarvest>> {
    let disks = &collector.sys.disks;
    let disk_filter = &collector.filters.disk_filter;
    let mount_filter = &collector.filters.mount_filter;

    Ok(disks
        .iter()
        .filter_map(|disk| {
            let name = {
                let name = disk.name();

                if name.is_empty() {
                    "No Name".to_string()
                } else {
                    name.to_os_string()
                        .into_string()
                        .unwrap_or_else(|_| "Name Unavailable".to_string())
                }
            };

            let mount_point = disk
                .mount_point()
                .as_os_str()
                .to_os_string()
                .into_string()
                .unwrap_or_else(|_| "Mount Unavailable".to_string());

            if keep_disk_entry(&name, &mount_point, disk_filter, mount_filter) {
                let free_space = disk.available_space();
                let total_space = disk.total_space();
                let used_space = total_space - free_space;

                Some(DiskHarvest {
                    name,
                    mount_point,
                    free_space: Some(free_space),
                    used_space: Some(used_space),
                    total_space: Some(total_space),
                })
            } else {
                None
            }
        })
        .collect())
}

//! Disk stats for Unix-like systems that aren't supported through other means.
//! Officially, for now, this means Linux and macOS.

mod file_systems;

mod usage;

cfg_if::cfg_if! {
    if #[cfg(target_os = "linux")] {
        mod linux;
        pub use linux::*;
    } else if #[cfg(target_os = "macos")] {
        mod other;
        use other::*;

        mod macos;
        pub use macos::*;
    } else {
        mod other;
        use other::*;
    }
}

use file_systems::*;
use usage::*;

use super::{DiskHarvest, keep_disk_entry};
use crate::collection::DataCollector;

/// Returns the disk usage of the mounted (and for now, physical) disks.
pub fn get_disk_usage(collector: &DataCollector) -> anyhow::Result<Vec<DiskHarvest>> {
    let disk_filter = &collector.filters.disk_filter;
    let mount_filter = &collector.filters.mount_filter;
    let mut vec_disks: Vec<DiskHarvest> = Vec::new();

    for partition in physical_partitions()? {
        let name = partition.get_device_name();
        let mount_point = partition.mount_point().to_string_lossy().to_string();

        // Precedence ordering in the case where name and mount filters disagree,
        // "allow" takes precedence over "deny".
        //
        // For implementation, we do this as follows:
        // 1. Is the entry allowed through any filter? That is, does it match an entry
        //    in a filter where `is_list_ignored` is `false`? If so, we always keep this
        //    entry.
        // 2. Is the entry denied through any filter? That is, does it match an entry in
        //    a filter where `is_list_ignored` is `true`? If so, we always deny this
        //    entry.
        // 3. Anything else is allowed.

        if keep_disk_entry(&name, &mount_point, disk_filter, mount_filter) {
            // The usage line can fail in some cases (for example, if you use Void Linux +
            // LUKS, see https://github.com/ClementTsang/bottom/issues/419 for details).
            if let Ok(usage) = partition.usage() {
                let total = usage.total();

                vec_disks.push(DiskHarvest {
                    free_space: Some(usage.free()),
                    used_space: Some(total - usage.available()),
                    total_space: Some(total),
                    mount_point,
                    name,
                });
            } else {
                vec_disks.push(DiskHarvest {
                    free_space: None,
                    used_space: None,
                    total_space: None,
                    mount_point,
                    name,
                });
            }
        }
    }

    Ok(vec_disks)
}

use std::str::FromStr;

use crate::multi_eq_ignore_ascii_case;

/// Known filesystems. Original list from
/// [heim](https://github.com/heim-rs/heim/blob/master/heim-disk/src/filesystem.rs).
///
/// All physical filesystems should have their own enum element and all virtual
/// filesystems will go into the [`FileSystem::Other`] element.
#[derive(Debug, Eq, PartialEq, Hash, Clone)]
#[non_exhaustive]
pub enum FileSystem {
    /// ext2 (<https://en.wikipedia.org/wiki/Ext2>)
    Ext2,

    /// ext3 (<https://en.wikipedia.org/wiki/Ext3>)
    Ext3,

    /// ext4 (<https://en.wikipedia.org/wiki/Ext4>)
    Ext4,

    /// FAT (<https://en.wikipedia.org/wiki/File_Allocation_Table>)
    VFat,

    /// exFAT (<https://en.wikipedia.org/wiki/ExFAT>)
    ExFat,

    /// F2FS (<https://en.wikipedia.org/wiki/F2FS>)
    F2fs,

    /// NTFS (<https://en.wikipedia.org/wiki/NTFS>)
    Ntfs,

    /// ZFS (<https://en.wikipedia.org/wiki/ZFS>)
    Zfs,

    /// HFS (<https://en.wikipedia.org/wiki/Hierarchical_File_System>)
    Hfs,

    /// HFS+ (<https://en.wikipedia.org/wiki/HFS_Plus>)
    HfsPlus,

    /// JFS (<https://en.wikipedia.org/wiki/JFS_(file_system)>)
    Jfs,

    /// ReiserFS 3 (<https://en.wikipedia.org/wiki/ReiserFS>)
    Reiser3,

    /// ReiserFS 4 (<https://en.wikipedia.org/wiki/Reiser4>)
    Reiser4,

    /// Btrfs (<https://en.wikipedia.org/wiki/Btrfs>)
    Btrfs,

    /// Bcachefs (<https://en.wikipedia.org/wiki/Bcachefs>)
    Bcachefs,

    /// MINIX FS (<https://en.wikipedia.org/wiki/MINIX_file_system>)
    Minix,

    /// NILFS (<https://en.wikipedia.org/wiki/NILFS>)
    Nilfs,

    /// XFS (<https://en.wikipedia.org/wiki/XFS>)
    Xfs,

    /// APFS (<https://en.wikipedia.org/wiki/Apple_File_System>)
    Apfs,

    /// FUSE (<https://en.wikipedia.org/wiki/Filesystem_in_Userspace>)
    FuseBlk,

    /// Some unspecified filesystem.
    Other(String),
}

impl FileSystem {
    /// Checks if filesystem is used for a physical devices.
    #[inline]
    pub fn is_physical(&self) -> bool {
        !self.is_virtual()
    }

    /// Checks if filesystem is used for a virtual devices (such as `tmpfs` or
    /// `smb` mounts).
    #[inline]
    pub fn is_virtual(&self) -> bool {
        matches!(self, FileSystem::Other(..))
    }

    #[expect(dead_code)]
    #[inline]
    /// Returns a string literal identifying this filesystem.
    pub fn as_str(&self) -> &str {
        match self {
            FileSystem::Ext2 => "ext2",
            FileSystem::Ext3 => "ext3",
            FileSystem::Ext4 => "ext4",
            FileSystem::VFat => "vfat",
            FileSystem::Ntfs => "ntfs",
            FileSystem::Zfs => "zfs",
            FileSystem::Hfs => "hfs",
            FileSystem::Reiser3 => "reiserfs",
            FileSystem::Reiser4 => "reiser4",
            FileSystem::FuseBlk => "fuseblk",
            FileSystem::ExFat => "exfat",
            FileSystem::F2fs => "f2fs",
            FileSystem::HfsPlus => "hfs+",
            FileSystem::Jfs => "jfs",
            FileSystem::Btrfs => "btrfs",
            FileSystem::Bcachefs => "bcachefs",
            FileSystem::Minix => "minix",
            FileSystem::Nilfs => "nilfs",
            FileSystem::Xfs => "xfs",
            FileSystem::Apfs => "apfs",
            FileSystem::Other(string) => string.as_str(),
        }
    }
}

impl FromStr for FileSystem {
    type Err = anyhow::Error;

    #[inline]
    fn from_str(s: &str) -> anyhow::Result<Self> {
        // Done like this as `eq_ignore_ascii_case` avoids a string allocation.
        Ok(if s.eq_ignore_ascii_case("ext2") {
            FileSystem::Ext2
        } else if s.eq_ignore_ascii_case("ext3") {
            FileSystem::Ext3
        } else if s.eq_ignore_ascii_case("ext4") {
            FileSystem::Ext4
        } else if multi_eq_ignore_ascii_case!(s, "msdos" | "vfat") {
            FileSystem::VFat
        } else if multi_eq_ignore_ascii_case!(s, "ntfs3" | "ntfs") {
            FileSystem::Ntfs
        } else if s.eq_ignore_ascii_case("zfs") {
            FileSystem::Zfs
        } else if s.eq_ignore_ascii_case("hfs") {
            FileSystem::Hfs
        } else if s.eq_ignore_ascii_case("reiserfs") {
            FileSystem::Reiser3
        } else if s.eq_ignore_ascii_case("reiser4") {
            FileSystem::Reiser4
        } else if s.eq_ignore_ascii_case("exfat") {
            FileSystem::ExFat
        } else if s.eq_ignore_ascii_case("f2fs") {
            FileSystem::F2fs
        } else if s.eq_ignore_ascii_case("hfsplus") {
            FileSystem::HfsPlus
        } else if s.eq_ignore_ascii_case("jfs") {
            FileSystem::Jfs
        } else if s.eq_ignore_ascii_case("btrfs") {
            FileSystem::Btrfs
        } else if s.eq_ignore_ascii_case("bcachefs") {
            FileSystem::Bcachefs
        } else if s.eq_ignore_ascii_case("minix") {
            FileSystem::Minix
        } else if multi_eq_ignore_ascii_case!(s, "nilfs" | "nilfs2") {
            FileSystem::Nilfs
        } else if s.eq_ignore_ascii_case("xfs") {
            FileSystem::Xfs
        } else if s.eq_ignore_ascii_case("apfs") {
            FileSystem::Apfs
        } else if s.eq_ignore_ascii_case("fuseblk") {
            FileSystem::FuseBlk
        } else {
            FileSystem::Other(s.to_string())
        })
    }
}

#[cfg(test)]
mod test {
    use std::str::FromStr;

    use super::FileSystem;

    #[test]
    fn file_system_from_str() {
        // Something supported
        assert_eq!(FileSystem::from_str("ext4").unwrap(), FileSystem::Ext4);
        assert_eq!(FileSystem::from_str("msdos").unwrap(), FileSystem::VFat);
        assert_eq!(FileSystem::from_str("vfat").unwrap(), FileSystem::VFat);

        // Something unsupported
        assert_eq!(
            FileSystem::from_str("this does not exist").unwrap(),
            FileSystem::Other("this does not exist".to_owned())
        );
    }
}

//! Based on [heim's implementation](https://github.com/heim-rs/heim/blob/master/heim-disk/src/sys/linux/counters.rs).

use std::{
    fs::File,
    io::{self, BufRead, BufReader},
    num::ParseIntError,
    str::FromStr,
};

use crate::collection::disks::IoCounters;

/// Copied from the `psutil` sources:
///
/// "man iostat" states that sectors are equivalent with blocks and have
/// a size of 512 bytes. Despite this value can be queried at runtime
/// via /sys/block/{DISK}/queue/hw_sector_size and results may vary
/// between 1k, 2k, or 4k... 512 appears to be a magic constant used
/// throughout Linux source code:
/// * <https://stackoverflow.com/a/38136179/376587>
/// * <https://lists.gt.net/linux/kernel/2241060>
/// * <https://github.com/giampaolo/psutil/issues/1305>
/// * <https://github.com/torvalds/linux/blob/4f671fe2f9523a1ea206f63fe60a7c7b3a56d5c7/include/linux/bio.h#L99>
/// * <https://lkml.org/lkml/2015/8/17/234>
const DISK_SECTOR_SIZE: u64 = 512;

impl FromStr for IoCounters {
    type Err = anyhow::Error;

    /// Converts a `&str` to an [`IoCounters`].
    ///
    /// Follows the format used in Linux 2.6+. Note that this completely ignores
    /// the following stats:
    /// - Discard stats from 4.18+
    /// - Flush stats from 5.5+
    ///
    /// <https://www.kernel.org/doc/Documentation/iostats.txt>
    /// <https://www.kernel.org/doc/Documentation/ABI/testing/procfs-diskstats>
    fn from_str(s: &str) -> anyhow::Result<IoCounters> {
        fn next_part<'a>(iter: &mut impl Iterator<Item = &'a str>) -> Result<&'a str, io::Error> {
            iter.next()
                .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))
        }

        fn next_part_to_u64<'a>(iter: &mut impl Iterator<Item = &'a str>) -> anyhow::Result<u64> {
            next_part(iter)?
                .parse()
                .map_err(|err: ParseIntError| err.into())
        }

        // Skip the major and minor numbers.
        let mut parts = s.split_whitespace().skip(2);

        let name = next_part(&mut parts)?.to_string();

        // Skip read count, read merged count.
        let mut parts = parts.skip(2);
        let read_bytes = next_part_to_u64(&mut parts)? * DISK_SECTOR_SIZE;

        // Skip read time seconds, write count, and write merged count.
        let mut parts = parts.skip(3);
        let write_bytes = next_part_to_u64(&mut parts)? * DISK_SECTOR_SIZE;

        Ok(IoCounters::new(name, read_bytes, write_bytes))
    }
}

/// Returns an iterator of disk I/O stats. Pulls data from `/proc/diskstats`.
pub fn io_stats() -> anyhow::Result<Vec<IoCounters>> {
    const PROC_DISKSTATS: &str = "/proc/diskstats";

    let mut results = vec![];
    let mut reader = BufReader::new(File::open(PROC_DISKSTATS)?);
    let mut line = String::new();

    // This saves us from doing a string allocation on each iteration compared to
    // `lines()`.
    while let Ok(bytes) = reader.read_line(&mut line) {
        if bytes > 0 {
            if let Ok(counters) = IoCounters::from_str(&line) {
                results.push(counters);
            }
            line.clear();
        } else {
            break;
        }
    }

    #[cfg(feature = "zfs")]
    {
        use crate::collection::disks::zfs_io_counters;
        if let Ok(mut zfs_io) = zfs_io_counters::zfs_io_stats() {
            results.append(&mut zfs_io);
        }
    }

    Ok(results)
}

//! Implementation based on [heim's](https://github.com/heim-rs/heim)
//! Unix disk usage.

use std::{
    ffi::CString,
    fs::File,
    io::{self, BufRead, BufReader},
    mem,
    path::{Path, PathBuf},
    str::FromStr,
};

use anyhow::bail;

use crate::collection::disks::unix::{FileSystem, Usage};

/// Representation of partition details. Based on [`heim`](https://github.com/heim-rs/heim/tree/master).
pub(crate) struct Partition {
    device: Option<String>,
    mount_point: PathBuf,
    fs_type: FileSystem,
}

impl Partition {
    /// Returns the device name, if there is one.
    #[inline]
    pub fn device(&self) -> Option<&str> {
        self.device.as_deref()
    }

    /// Returns the mount point for this partition.
    #[inline]
    pub fn mount_point(&self) -> &Path {
        self.mount_point.as_path()
    }

    /// Returns the [`FileSystem`] of this partition.
    #[inline]
    pub fn fs_type(&self) -> &FileSystem {
        &self.fs_type
    }

    /// Returns the device name for the partition.
    pub fn get_device_name(&self) -> String {
        if let Some(device) = self.device() {
            // See if this disk is actually mounted elsewhere on Linux. This is a workaround
            // properly map I/O in some cases (i.e. disk encryption, https://github.com/ClementTsang/bottom/issues/419).
            if let Ok(path) = std::fs::read_link(device) {
                if path.is_absolute() {
                    path.into_os_string()
                        .into_string()
                        .unwrap_or_else(|_| "Name Unavailable".to_string())
                } else {
                    let mut combined_path = PathBuf::new();
                    combined_path.push(device);
                    combined_path.pop(); // Pop the current file...
                    combined_path.push(path);

                    if let Ok(canon_path) = std::fs::canonicalize(combined_path) {
                        // Resolve the local path into an absolute one...
                        canon_path
                            .into_os_string()
                            .into_string()
                            .unwrap_or_else(|_| "Name Unavailable".to_string())
                    } else {
                        device.to_owned()
                    }
                }
            } else {
                device.to_owned()
            }
        } else {
            "Name Unavailable".to_string()
        }
    }

    /// Returns the usage stats for this partition.
    pub fn usage(&self) -> anyhow::Result<Usage> {
        // TODO: This might be unoptimal.
        let path = self
            .mount_point
            .to_str()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))
            .and_then(|string| {
                CString::new(string).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
            })
            .map_err(|e| anyhow::anyhow!("invalid path: {e:?}"))?;

        let mut vfs = mem::MaybeUninit::<libc::statvfs>::uninit();

        // SAFETY: libc call, `path` is a valid C string and buf is a valid pointer to
        // write to.
        let result = unsafe { libc::statvfs(path.as_ptr(), vfs.as_mut_ptr()) };

        if result == 0 {
            // SAFETY: If result is 0, it succeeded, and vfs should be non-null.
            let vfs = unsafe { vfs.assume_init() };
            Ok(Usage::new(vfs))
        } else {
            Err(anyhow::anyhow!(
                "statvfs had an issue getting info from {path:?}"
            ))
        }
    }
}

fn fix_mount_point(s: &str) -> String {
    const ESCAPED_BACKSLASH: &str = "\\134";
    const ESCAPED_SPACE: &str = "\\040";
    const ESCAPED_TAB: &str = "\\011";
    const ESCAPED_NEWLINE: &str = "\\012";

    s.replace(ESCAPED_BACKSLASH, "\\")
        .replace(ESCAPED_SPACE, " ")
        .replace(ESCAPED_TAB, "\t")
        .replace(ESCAPED_NEWLINE, "\n")
}

impl FromStr for Partition {
    type Err = anyhow::Error;

    fn from_str(line: &str) -> anyhow::Result<Partition> {
        // Example: `/dev/sda3 /home ext4 rw,relatime,data=ordered 0 0`
        let mut parts = line.trim_start().splitn(5, ' ');

        let device = match parts.next() {
            Some("none") => None,
            Some(device) => Some(device.to_string()),
            None => {
                bail!("missing device");
            }
        };

        let mount_point = match parts.next() {
            Some(mount_point) => PathBuf::from(fix_mount_point(mount_point)),
            None => {
                bail!("missing mount point");
            }
        };
        let fs_type = match parts.next() {
            Some(fs) => FileSystem::from_str(fs)?,
            _ => {
                bail!("missing filesystem type");
            }
        };

        Ok(Partition {
            device,
            mount_point,
            fs_type,
        })
    }
}

#[expect(dead_code)]
/// Returns a [`Vec`] containing all partitions.
pub(crate) fn partitions() -> anyhow::Result<Vec<Partition>> {
    const PROC_MOUNTS: &str = "/proc/mounts";

    let mut results = vec![];
    let mut reader = BufReader::new(File::open(PROC_MOUNTS)?);
    let mut line = String::new();

    // This saves us from doing a string allocation on each iteration compared to
    // `lines()`.
    while let Ok(bytes) = reader.read_line(&mut line) {
        if bytes > 0 {
            if let Ok(partition) = Partition::from_str(&line) {
                results.push(partition);
            }

            line.clear();
        } else {
            break;
        }
    }

    Ok(results)
}

/// Returns a [`Vec`] containing all *physical* partitions. This is defined by
/// [`FileSystem::is_physical()`].
pub(crate) fn physical_partitions() -> anyhow::Result<Vec<Partition>> {
    const PROC_MOUNTS: &str = "/proc/mounts";

    let mut results = vec![];
    let mut reader = BufReader::new(File::open(PROC_MOUNTS)?);
    let mut line = String::new();

    // This saves us from doing a string allocation on each iteration compared to
    // `lines()`.
    while let Ok(bytes) = reader.read_line(&mut line) {
        if bytes > 0 {
            if let Ok(partition) = Partition::from_str(&line) {
                if partition.fs_type().is_physical() {
                    results.push(partition);
                }
            }

            line.clear();
        } else {
            break;
        }
    }

    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fix_mount_point() {
        let line = "/run/media/test/Samsung\\040980";

        assert_eq!(fix_mount_point(line), "/run/media/test/Samsung 980");
    }
}

//! Based on [heim's implementation](https://github.com/heim-rs/heim/blob/master/heim-disk/src/sys/macos/counters.rs).

use super::io_kit::{self, get_dict, get_disks, get_i64, get_string};
use crate::collection::disks::IoCounters;

fn get_device_io(device: io_kit::IoObject) -> anyhow::Result<IoCounters> {
    let parent = device.service_parent()?;

    // XXX: Re: Conform check being disabled.
    //
    // Okay, so this is weird.
    //
    // The problem is that if I have this check - this is what sources like psutil
    // use, for example (see https://github.com/giampaolo/psutil/blob/7eadee31db2f038763a3a6f978db1ea76bbc4674/psutil/_psutil_osx.c#LL1422C20-L1422C20)
    // then this will only return stuff like disk0.
    //
    // The problem with this is that there is *never* a disk0 *disk* entry to
    // correspond to this, so there will be entries like disk1 or whatnot.
    // Someone's done some digging on the gopsutil repo (https://github.com/shirou/gopsutil/issues/855#issuecomment-610016435), and it seems
    // like this is a consequence of how Apple does logical volumes.
    //
    // So with all that said, what I've found is that I *can* still get a mapping -
    // but I have to disable the conform check, which... is weird. I'm not sure
    // if this is valid at all. But it *does* seem to match Activity Monitor
    // with regards to disk activity, so... I guess we can leave this for
    // now...?

    // if !parent.conforms_to_block_storage_driver() {
    //     anyhow::bail!("{parent:?}, the parent of {device:?} does not conform to
    // IOBlockStorageDriver") }

    let disk_props = device.properties()?;
    let parent_props = parent.properties()?;

    let name = get_string(&disk_props, "BSD Name")?;
    let stats = get_dict(&parent_props, "Statistics")?;

    let read_bytes = get_i64(&stats, "Bytes (Read)")? as u64;
    let write_bytes = get_i64(&stats, "Bytes (Write)")? as u64;

    // let read_count = stats.get_i64("Operations (Read)")? as u64;
    // let write_count = stats.get_i64("Operations (Write)")? as u64;

    Ok(IoCounters::new(name, read_bytes, write_bytes))
}

/// Returns an iterator of disk I/O stats. Pulls data through IOKit.
pub fn io_stats() -> anyhow::Result<Vec<IoCounters>> {
    Ok(get_disks()?.filter_map(|d| get_device_io(d).ok()).collect())
}

//! C FFI bindings for [IOKit](https://developer.apple.com/documentation/iokit/).
//!
//! Based on [heim](https://github.com/heim-rs/heim/blob/master/heim-common/src/sys/macos/iokit/io_master_port.rs)
//! and [sysinfo's implementation](https://github.com/GuillaumeGomez/sysinfo/blob/master/src/apple/macos/ffi.rs).
//!
//! Ideally, we can remove this if sysinfo ever gains disk I/O capabilities.

use core_foundation::{
    base::{CFAllocatorRef, mach_port_t},
    dictionary::CFMutableDictionaryRef,
};
use libc::c_char;
use mach2::{kern_return::kern_return_t, port::MACH_PORT_NULL};

#[expect(non_camel_case_types)]
pub type io_object_t = mach_port_t;

#[expect(non_camel_case_types)]
pub type io_iterator_t = io_object_t;
#[expect(non_camel_case_types)]
pub type io_registry_entry_t = io_object_t;

pub type IOOptionBits = u32;

/// See https://github.com/1kc/librazermacos/pull/27#issuecomment-1042368531.
#[expect(non_upper_case_globals)]
pub const kIOMasterPortDefault: mach_port_t = MACH_PORT_NULL;

#[expect(non_upper_case_globals)]
pub const kIOServicePlane: &str = "IOService\0";

#[expect(non_upper_case_globals)]
pub const kIOMediaClass: &str = "IOMedia\0";

// SAFETY: Bindings like this are inherently unsafe. See [here](https://developer.apple.com/documentation/iokit) for
// more details.
unsafe extern "C" {

    pub fn IOServiceGetMatchingServices(
        mainPort: mach_port_t, matching: CFMutableDictionaryRef, existing: *mut io_iterator_t,
    ) -> kern_return_t;

    pub fn IOServiceMatching(name: *const c_char) -> CFMutableDictionaryRef;

    pub fn IOIteratorNext(iterator: io_iterator_t) -> io_object_t;

    pub fn IOObjectRelease(obj: io_object_t) -> kern_return_t;

    pub fn IORegistryEntryGetParentEntry(
        entry: io_registry_entry_t, plane: *const libc::c_char, parent: *mut io_registry_entry_t,
    ) -> kern_return_t;

    // pub fn IOObjectConformsTo(object: io_object_t, className: *const
    // libc::c_char) -> mach2::boolean::boolean_t;

    pub fn IORegistryEntryCreateCFProperties(
        entry: io_registry_entry_t, properties: *mut CFMutableDictionaryRef,
        allocator: CFAllocatorRef, options: IOOptionBits,
    ) -> kern_return_t;

}

use anyhow::bail;
use mach2::kern_return;

use super::{IoIterator, bindings::*};

pub fn get_disks() -> anyhow::Result<IoIterator> {
    let mut media_iter: io_iterator_t = 0;

    // SAFETY: This is a safe syscall via IOKit, all the arguments should be safe.
    let result = unsafe {
        IOServiceGetMatchingServices(
            kIOMasterPortDefault,
            IOServiceMatching(kIOMediaClass.as_ptr().cast()),
            &mut media_iter,
        )
    };

    if result == kern_return::KERN_SUCCESS {
        Ok(media_iter.into())
    } else {
        bail!("IOServiceGetMatchingServices failed, error code {result}");
    }
}

//! Based on [heim's](https://github.com/heim-rs/heim/blob/master/heim-common/src/sys/macos/iokit/io_iterator.rs).
//! implementation.

use std::ops::{Deref, DerefMut};

use mach2::kern_return;

use super::{bindings::*, io_object::IoObject};

/// Safe wrapper around the IOKit `io_iterator_t` type.
#[derive(Debug)]
pub struct IoIterator(io_iterator_t);

impl From<io_iterator_t> for IoIterator {
    fn from(iter: io_iterator_t) -> IoIterator {
        IoIterator(iter)
    }
}

impl Deref for IoIterator {
    type Target = io_iterator_t;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for IoIterator {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Iterator for IoIterator {
    type Item = IoObject;

    fn next(&mut self) -> Option<Self::Item> {
        // Basically, we just stop when we hit 0.

        // SAFETY: IOKit call, the passed argument (an `io_iterator_t`) is what is
        // expected.
        match unsafe { IOIteratorNext(self.0) } {
            0 => None,
            io_object => Some(IoObject::from(io_object)),
        }
    }
}

impl Drop for IoIterator {
    fn drop(&mut self) {
        // SAFETY: IOKit call, the passed argument (an `io_iterator_t`) is what is
        // expected.
        let result = unsafe { IOObjectRelease(self.0) };
        assert_eq!(result, kern_return::KERN_SUCCESS);
    }
}

//! Based on [heim's](https://github.com/heim-rs/heim/blob/master/heim-common/src/sys/macos/iokit/io_object.rs)
//! implementation.

use std::mem;

use anyhow::{anyhow, bail};
use core_foundation::{
    base::{CFType, TCFType, ToVoid, kCFAllocatorDefault},
    dictionary::{
        CFDictionary, CFDictionaryGetTypeID, CFDictionaryRef, CFMutableDictionary,
        CFMutableDictionaryRef,
    },
    number::{CFNumber, CFNumberGetTypeID},
    string::{CFString, CFStringGetTypeID},
};
use mach2::kern_return;

use super::bindings::*;

/// Safe wrapper around the IOKit `io_object_t` type.
#[derive(Debug)]
pub struct IoObject(io_object_t);

impl IoObject {
    /// Returns a typed dictionary with this object's properties.
    pub fn properties(&self) -> anyhow::Result<CFDictionary<CFString, CFType>> {
        // SAFETY: The IOKit call should be fine, the arguments are safe. The
        // `assume_init` should also be fine, as we guard against it with a
        // check against `result` to ensure it succeeded.
        unsafe {
            let mut props = mem::MaybeUninit::<CFMutableDictionaryRef>::uninit();

            let result = IORegistryEntryCreateCFProperties(
                self.0,
                props.as_mut_ptr(),
                kCFAllocatorDefault,
                0,
            );

            if result != kern_return::KERN_SUCCESS {
                bail!("IORegistryEntryCreateCFProperties failed, error code {result}.")
            } else {
                let props = props.assume_init();
                Ok(CFMutableDictionary::wrap_under_create_rule(props).to_immutable())
            }
        }
    }

    /// Gets the [`kIOServicePlane`] parent [`io_object_t`] for this
    /// [`io_object_t`], if there is one.
    pub fn service_parent(&self) -> anyhow::Result<IoObject> {
        let mut parent: io_registry_entry_t = 0;

        // SAFETY: IOKit call, the arguments should be safe.
        let result = unsafe {
            IORegistryEntryGetParentEntry(self.0, kIOServicePlane.as_ptr().cast(), &mut parent)
        };

        if result != kern_return::KERN_SUCCESS {
            bail!("IORegistryEntryGetParentEntry failed, error code {result}.")
        } else {
            Ok(parent.into())
        }
    }

    // pub fn conforms_to_block_storage_driver(&self) -> bool {
    //     // SAFETY: IOKit call, the arguments should be safe.
    //     let result =
    //         unsafe { IOObjectConformsTo(self.0,
    // "IOBlockStorageDriver\0".as_ptr().cast()) };

    //     result != 0
    // }
}

impl From<io_object_t> for IoObject {
    fn from(obj: io_object_t) -> IoObject {
        IoObject(obj)
    }
}

impl Drop for IoObject {
    fn drop(&mut self) {
        // SAFETY: IOKit call, the argument here (an `io_object_t`) should be safe and
        // expected.
        let result = unsafe { IOObjectRelease(self.0) };
        assert_eq!(result, kern_return::KERN_SUCCESS);
    }
}

pub fn get_dict(
    dict: &CFDictionary<CFString, CFType>, raw_key: &'static str,
) -> anyhow::Result<CFDictionary<CFString, CFType>> {
    let key = CFString::from_static_string(raw_key);

    dict.find(&key)
        .map(|value_ref| {
            // SAFETY: Only used for debug asserts, system API call that should be safe.
            unsafe {
                debug_assert!(value_ref.type_of() == CFDictionaryGetTypeID());
            }

            // "Casting" `CFDictionary<*const void, *const void>` into a needed dict type
            let ptr = value_ref.to_void() as CFDictionaryRef;

            // SAFETY: System API call, it should be safe?
            unsafe { CFDictionary::wrap_under_get_rule(ptr) }
        })
        .ok_or_else(|| anyhow!("missing key"))
}

pub fn get_i64(
    dict: &CFDictionary<CFString, CFType>, raw_key: &'static str,
) -> anyhow::Result<i64> {
    let key = CFString::from_static_string(raw_key);

    dict.find(&key)
        .and_then(|value_ref| {
            // SAFETY: Only used for debug asserts, system API call that should be safe.
            unsafe {
                debug_assert!(value_ref.type_of() == CFNumberGetTypeID());
            }
            value_ref.downcast::<CFNumber>()
        })
        .and_then(|number| number.to_i64())
        .ok_or_else(|| anyhow!("missing key"))
}

pub fn get_string(
    dict: &CFDictionary<CFString, CFType>, raw_key: &'static str,
) -> anyhow::Result<String> {
    let key = CFString::from_static_string(raw_key);

    dict.find(&key)
        .and_then(|value_ref| {
            // SAFETY: Only used for debug asserts, system API call that should be safe.
            unsafe {
                debug_assert!(value_ref.type_of() == CFStringGetTypeID());
            }

            value_ref.downcast::<CFString>()
        })
        .map(|cf_string| cf_string.to_string())
        .ok_or_else(|| anyhow!("missing key"))
}

//! Based on [heim's](https://github.com/heim-rs/heim/blob/master/heim-disk/src/sys/unix/bindings/mod.rs)
//! implementation.

use std::io::Error;

const MNT_NOWAIT: libc::c_int = 2;

// SAFETY: Bindings like this are inherently unsafe.
unsafe extern "C" {
    fn getfsstat64(buf: *mut libc::statfs, bufsize: libc::c_int, flags: libc::c_int)
    -> libc::c_int;
}

/// Returns all the mounts on the system at the moment.
pub(crate) fn mounts() -> anyhow::Result<Vec<libc::statfs>> {
    // SAFETY: System API FFI call, arguments should be correct.
    let expected_len = unsafe { getfsstat64(std::ptr::null_mut(), 0, MNT_NOWAIT) };

    let mut mounts: Vec<libc::statfs> = Vec::with_capacity(expected_len as usize);

    // SAFETY: System API FFI call, arguments should be correct.
    let result = unsafe {
        getfsstat64(
            mounts.as_mut_ptr(),
            std::mem::size_of::<libc::statfs>() as libc::c_int * expected_len,
            MNT_NOWAIT,
        )
    };

    if result == -1 {
        Err(anyhow::Error::from(Error::last_os_error()).context("getfsstat64"))
    } else {
        debug_assert_eq!(
            expected_len, result,
            "Expected {expected_len} statfs entries, but instead got {result} entries",
        );

        // SAFETY: We have a debug assert check, and if `result` is not correct (-1), we
        // check against it. Otherwise, getfsstat64 should return the number of
        // statfs structures if it succeeded.
        //
        // Source: https://man.freebsd.org/cgi/man.cgi?query=getfsstat&sektion=2&format=html
        unsafe {
            mounts.set_len(result as usize);
        }
        Ok(mounts)
    }
}

use std::{
    ffi::{CStr, CString},
    os::unix::prelude::OsStrExt,
    path::{Path, PathBuf},
    str::FromStr,
};

use anyhow::bail;

use super::bindings;
use crate::collection::disks::unix::{FileSystem, Usage};

pub(crate) struct Partition {
    device: String,
    mount_point: PathBuf,
    fs_type: FileSystem,
}

impl Partition {
    /// Returns the mount point for this partition.
    #[inline]
    pub fn mount_point(&self) -> &Path {
        self.mount_point.as_path()
    }

    /// Returns the [`FileSystem`] of this partition.
    #[inline]
    pub fn fs_type(&self) -> &FileSystem {
        &self.fs_type
    }

    /// Returns the usage stats for this partition.
    pub fn usage(&self) -> anyhow::Result<Usage> {
        let path = CString::new(self.mount_point().as_os_str().as_bytes())?;
        let mut vfs = std::mem::MaybeUninit::<libc::statvfs>::uninit();

        // SAFETY: System API call. Arguments should be correct.
        let result = unsafe { libc::statvfs(path.as_ptr(), vfs.as_mut_ptr()) };

        if result == 0 {
            // SAFETY: We check that it succeeded (result is 0), which means vfs should be
            // populated.
            Ok(Usage::new(unsafe { vfs.assume_init() }))
        } else {
            bail!("statvfs failed to get the disk usage for disk {path:?}")
        }
    }

    /// Returns the device name.
    #[inline]
    pub fn get_device_name(&self) -> String {
        self.device.clone()
    }
}

fn partitions_iter() -> anyhow::Result<impl Iterator<Item = Partition>> {
    let mounts = bindings::mounts()?;

    unsafe fn ptr_to_cow<'a>(ptr: *const i8) -> std::borrow::Cow<'a, str> {
        unsafe { CStr::from_ptr(ptr).to_string_lossy() }
    }

    Ok(mounts.into_iter().map(|stat| {
        // SAFETY: Should be a non-null pointer.
        let device = unsafe { ptr_to_cow(stat.f_mntfromname.as_ptr()).to_string() };

        let fs_type = {
            // SAFETY: Should be a non-null pointer.
            let fs_type_str = unsafe { ptr_to_cow(stat.f_fstypename.as_ptr()) };
            FileSystem::from_str(&fs_type_str).unwrap_or(FileSystem::Other(fs_type_str.to_string()))
        };

        let mount_point = {
            // SAFETY: Should be a non-null pointer.
            let path_str = unsafe { ptr_to_cow(stat.f_mntonname.as_ptr()).to_string() };
            PathBuf::from(path_str)
        };

        Partition {
            device,
            mount_point,
            fs_type,
        }
    }))
}

#[expect(dead_code)]
/// Returns a [`Vec`] containing all partitions.
pub(crate) fn partitions() -> anyhow::Result<Vec<Partition>> {
    partitions_iter().map(|iter| iter.collect())
}

/// Returns a [`Vec`] containing all *physical* partitions. This is defined by
/// [`FileSystem::is_physical()`].
pub(crate) fn physical_partitions() -> anyhow::Result<Vec<Partition>> {
    partitions_iter().map(|iter| {
        iter.filter(|partition| partition.fs_type().is_physical())
            .collect()
    })
}

pub struct Usage(libc::statvfs);

// Note that x86 returns `u32` values while x86-64 returns `u64`s, so we convert
// everything to `u64` for consistency.
#[allow(clippy::useless_conversion)]
impl Usage {
    pub(crate) fn new(vfs: libc::statvfs) -> Self {
        Self(vfs)
    }

    /// Returns the total number of bytes available.
    pub fn total(&self) -> u64 {
        u64::from(self.0.f_blocks) * u64::from(self.0.f_frsize)
    }

    /// Returns the available number of bytes used. Note this is not necessarily
    /// the same as [`Usage::free`].
    pub fn available(&self) -> u64 {
        u64::from(self.0.f_bfree) * u64::from(self.0.f_frsize)
    }

    #[expect(dead_code)]
    /// Returns the total number of bytes used. Equal to `total - available` on
    /// Unix.
    pub fn used(&self) -> u64 {
        let avail_to_root = u64::from(self.0.f_bfree) * u64::from(self.0.f_frsize);
        self.total() - avail_to_root
    }

    /// Returns the total number of bytes free. Note this is not necessarily the
    /// same as [`Usage::available`].
    pub fn free(&self) -> u64 {
        u64::from(self.0.f_bavail) * u64::from(self.0.f_frsize)
    }
}

//! Disk stats via sysinfo.

mod bindings;

use bindings::*;
use itertools::Itertools;

use super::{DiskHarvest, keep_disk_entry};
use crate::collection::{DataCollector, disks::IoCounters};

/// Returns I/O stats.
pub(crate) fn io_stats() -> anyhow::Result<Vec<IoCounters>> {
    let volume_io = all_volume_io()?;

    Ok(volume_io
        .into_iter()
        .map_ok(|(performance, volume_name)| {
            let name = volume_name;
            let read_bytes = performance.BytesRead as u64;
            let write_bytes = performance.BytesWritten as u64;

            IoCounters::new(name, read_bytes, write_bytes)
        })
        .flatten()
        .collect::<Vec<_>>())
}

pub(crate) fn get_disk_usage(collector: &DataCollector) -> anyhow::Result<Vec<DiskHarvest>> {
    let disks = &collector.sys.disks;
    let disk_filter = &collector.filters.disk_filter;
    let mount_filter = &collector.filters.mount_filter;

    Ok(disks
        .iter()
        .filter_map(|disk| {
            let name = {
                let name = disk.name();

                if name.is_empty() {
                    "No Name".to_string()
                } else {
                    name.to_os_string()
                        .into_string()
                        .unwrap_or_else(|_| "Name Unavailable".to_string())
                }
            };

            let mount_point = disk
                .mount_point()
                .as_os_str()
                .to_os_string()
                .into_string()
                .unwrap_or_else(|_| "Mount Unavailable".to_string());

            let volume_name = volume_name_from_mount(&mount_point).ok();

            if keep_disk_entry(&name, &mount_point, disk_filter, mount_filter) {
                let free_space = disk.available_space();
                let total_space = disk.total_space();
                let used_space = total_space - free_space;

                Some(DiskHarvest {
                    name,
                    mount_point,
                    volume_name,
                    free_space: Some(free_space),
                    used_space: Some(used_space),
                    total_space: Some(total_space),
                })
            } else {
                None
            }
        })
        .collect())
}

//! Windows bindings to get disk I/O counters.

use std::{
    ffi::OsString,
    io, mem,
    os::windows::prelude::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

use anyhow::bail;
use windows::Win32::{
    Foundation::{self, CloseHandle, HANDLE},
    Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
        FindFirstVolumeW, FindNextVolumeW, FindVolumeClose, GetVolumeNameForVolumeMountPointW,
        OPEN_EXISTING,
    },
    System::{
        IO::DeviceIoControl,
        Ioctl::{DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE},
    },
};

/// Returns the I/O for a given volume.
///
/// Based on [psutil's implementation](https://github.com/giampaolo/psutil/blob/52fe5517f716dedf9c9918e56325e49a49146130/psutil/arch/windows/disk.c#L78-L83)
/// and [heim's implementation](https://github.com/heim-rs/heim/blob/master/heim-disk/src/sys/windows/bindings/perf.rs).
fn volume_io(volume: &Path) -> anyhow::Result<DISK_PERFORMANCE> {
    if volume.is_file() {
        // We assume the volume is a directory, so bail ASAP if it isn't.
        bail!("Expects a directory to be passed in.");
    }

    let volume = {
        let mut wide_path = volume.as_os_str().encode_wide().collect::<Vec<_>>();

        // We replace the trailing backslash and replace it with a \0.
        wide_path.pop();
        wide_path.push(0x0000);

        wide_path
    };

    // SAFETY: API call, arguments should be correct. We must also check after the
    // call to ensure it is valid.
    let h_device = unsafe {
        CreateFileW(
            windows::core::PCWSTR(volume.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(Foundation::HANDLE::default()),
        )?
    };

    if h_device.is_invalid() {
        bail!("Invalid handle value: {:?}", io::Error::last_os_error());
    }

    let mut disk_performance = DISK_PERFORMANCE::default();
    let mut bytes_returned = 0;

    // SAFETY: This should be safe, we'll manually check the results and the
    // arguments should be valid.
    let ret = unsafe {
        DeviceIoControl(
            h_device,
            IOCTL_DISK_PERFORMANCE,
            None,
            0,
            Some(&mut disk_performance as *mut _ as _),
            mem::size_of::<DISK_PERFORMANCE>() as u32,
            Some(&mut bytes_returned),
            None,
        )
    };

    // SAFETY: This should be safe, we will check the result as well.
    let handle_result = unsafe { CloseHandle(h_device) };
    if let Err(err) = handle_result {
        bail!("Handle error: {err:?}");
    }

    if let Err(err) = ret {
        bail!("Device I/O error: {err:?}");
    } else {
        Ok(disk_performance)
    }
}

fn current_volume(buffer: &[u16]) -> PathBuf {
    let first_null = buffer.iter().position(|byte| *byte == 0x00).unwrap_or(0);
    let path_string = OsString::from_wide(&buffer[..first_null]);

    PathBuf::from(path_string)
}

fn close_find_handle(handle: HANDLE) -> anyhow::Result<()> {
    // Clean up the handle.
    // SAFETY: This should be safe, we will check the result as well.
    let res = unsafe { FindVolumeClose(handle) };
    Ok(res?)
}

/// Returns the I/O for all volumes.
///
/// Based on [psutil's implementation](https://github.com/giampaolo/psutil/blob/52fe5517f716dedf9c9918e56325e49a49146130/psutil/arch/windows/disk.c#L78-L83)
/// and [heim's implementation](https://github.com/heim-rs/heim/blob/master/heim-disk/src/sys/windows/bindings/perf.rs).
pub(crate) fn all_volume_io() -> anyhow::Result<Vec<anyhow::Result<(DISK_PERFORMANCE, String)>>> {
    const ERROR_NO_MORE_FILES: i32 = Foundation::ERROR_NO_MORE_FILES.0 as i32;
    let mut ret = vec![];
    let mut buffer = [0_u16; Foundation::MAX_PATH as usize];

    // Get the first volume and add the stats needed.
    // SAFETY: We must verify the handle is correct. If no volume is found, it will
    // be set to `INVALID_HANDLE_VALUE`.
    let handle = unsafe { FindFirstVolumeW(&mut buffer) }?;
    if handle.is_invalid() {
        bail!("Invalid handle value: {:?}", io::Error::last_os_error());
    }

    {
        let volume = current_volume(&buffer);
        ret.push(volume_io(&volume).map(|res| (res, volume.to_string_lossy().to_string())));
    }

    // Now iterate until there are no more volumes.
    while unsafe { FindNextVolumeW(handle, &mut buffer) }.is_ok() {
        let volume = current_volume(&buffer);
        ret.push(volume_io(&volume).map(|res| (res, volume.to_string_lossy().to_string())));
    }

    let err = io::Error::last_os_error();
    match err.raw_os_error() {
        Some(ERROR_NO_MORE_FILES) => {
            // Iteration completed successfully, continue on.
        }
        _ => {
            // Some error occurred.
            close_find_handle(handle)?;
            bail!("Error while iterating over volumes: {err:?}");
        }
    }

    close_find_handle(handle)?;

    Ok(ret)
}

/// Returns the volume name from a mount name if possible.
pub(crate) fn volume_name_from_mount(mount: &str) -> anyhow::Result<String> {
    // According to winapi docs 50 is a reasonable length to accommodate the volume
    // path https://docs.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getvolumenameforvolumemountpointw
    const VOLUME_MAX_LEN: usize = 50;

    let mount = {
        let mount_path = Path::new(mount);
        let mut wide_path = mount_path.as_os_str().encode_wide().collect::<Vec<_>>();

        // Always push on a \0 character, without this it will occasionally break.
        wide_path.push(0x0000);

        wide_path
    };
    let mut buffer = [0_u16; VOLUME_MAX_LEN];

    // SAFETY: API call, we must check the result for validating safety.
    let result = unsafe {
        GetVolumeNameForVolumeMountPointW(windows::core::PCWSTR(mount.as_ptr()), &mut buffer)
    };

    if let Err(err) = result {
        bail!("Could not get volume name for mount point: {err:?}");
    } else {
        Ok(current_volume(&buffer).to_string_lossy().to_string())
    }
}

use crate::collection::disks::IoCounters;

/// Returns zpool I/O stats. Pulls data from `sysctl
/// kstat.zfs.{POOL}.dataset.{objset-*}`
#[cfg(target_os = "freebsd")]
pub fn zfs_io_stats() -> anyhow::Result<Vec<IoCounters>> {
    use sysctl::Sysctl;
    let zfs_ctls: Vec<_> = sysctl::Ctl::new("kstat.zfs.")?
        .into_iter()
        .filter_map(|e| {
            e.ok().and_then(|ctl| {
                let name = ctl.name();
                if let Ok(name) = name {
                    if name.contains("objset-")
                        && (name.contains("dataset_name")
                            || name.contains("nwritten")
                            || name.contains("nread"))
                    {
                        Some(ctl)
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
        })
        .collect();

    use itertools::Itertools;
    let results: Vec<IoCounters> = zfs_ctls
        .iter()
        .chunks(3)
        .into_iter()
        .filter_map(|chunk| {
            let mut nread = 0;
            let mut nwrite = 0;
            let mut ds_name = String::new();
            for ctl in chunk {
                if let Ok(name) = ctl.name() {
                    if name.contains("dataset_name") {
                        ds_name = ctl.value_string().ok()?;
                    } else if name.contains("nread") {
                        if let Ok(sysctl::CtlValue::U64(val)) = ctl.value() {
                            nread = val;
                        }
                    } else if name.contains("nwritten") {
                        if let Ok(sysctl::CtlValue::U64(val)) = ctl.value() {
                            nwrite = val;
                        }
                    }
                }
            }
            Some(IoCounters::new(ds_name, nread, nwrite))
        })
        .collect();
    Ok(results)
}

/// Returns zpool I/O stats. Pulls data from `/proc/spl/kstat/zfs/*/objset-*`.
#[cfg(target_os = "linux")]
pub fn zfs_io_stats() -> anyhow::Result<Vec<IoCounters>> {
    if let Ok(zpools) = std::fs::read_dir("/proc/spl/kstat/zfs") {
        let zpools_vec: Vec<std::path::PathBuf> = zpools
            .filter_map(|e| {
                e.ok().and_then(|d| {
                    let p = d.path();
                    if p.is_dir() { Some(p) } else { None }
                })
            })
            .collect();
        let results = zpools_vec
            .iter()
            .filter_map(|zpool| {
                // go through each pool
                if let Ok(datasets) = std::fs::read_dir(zpool) {
                    let datasets_vec: Vec<std::path::PathBuf> =
                        datasets // go through dataset
                            .filter_map(|e| {
                                e.ok().and_then(|d| {
                                    let p = d.path();
                                    if p.is_file() && p.to_str()?.contains("objset-") {
                                        Some(p)
                                    } else {
                                        None
                                    }
                                })
                            })
                            .collect();
                    let io_counters: Vec<IoCounters> = datasets_vec
                        .iter()
                        .filter_map(|ds| {
                            // get io-counter from each dataset
                            if let Ok(contents) = std::fs::read_to_string(ds) {
                                let mut read = 0;
                                let mut write = 0;
                                let mut name = "";
                                contents.lines().for_each(|line| {
                                    if let Some((label, value)) = line.split_once(' ') {
                                        match label {
                                            "dataset_name" => {
                                                if let Some((_type, val)) =
                                                    value.trim_start().rsplit_once(' ')
                                                {
                                                    name = val;
                                                }
                                            }
                                            "nwritten" => {
                                                if let Some((_type, val)) =
                                                    value.trim_start().rsplit_once(' ')
                                                {
                                                    if let Ok(number) = val.parse::<u64>() {
                                                        write = number;
                                                    }
                                                }
                                            }
                                            "nread" => {
                                                if let Some((_type, val)) =
                                                    value.trim_start().rsplit_once(' ')
                                                {
                                                    if let Ok(number) = val.parse::<u64>() {
                                                        read = number;
                                                    }
                                                }
                                            }
                                            _ => {}
                                        }
                                    }
                                });

                                let counter = IoCounters::new(name.to_owned(), read, write);
                                Some(counter)
                            } else {
                                None
                            }
                        })
                        .collect();
                    Some(io_counters)
                } else {
                    None
                }
            })
            .flatten()
            .collect(); // combine io-counters
        Ok(results)
    } else {
        Err(anyhow::anyhow!("Unable to open zfs proc directory"))
    }
}

use anyhow::anyhow;

/// An error to do with data collection.
#[derive(Debug)]
pub enum CollectionError {
    /// A general error to propagate back up. A wrapper around
    /// [`anyhow::Error`].
    General(anyhow::Error),

    /// The collection is unsupported.
    #[allow(
        dead_code,
        reason = "this is not used if everything is supported for the platform"
    )]
    Unsupported,
}

impl std::fmt::Display for CollectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CollectionError::General(err) => err.fmt(f),
            CollectionError::Unsupported => {
                write!(
                    f,
                    "bottom does not support this type of data collection for this platform."
                )
            }
        }
    }
}

impl std::error::Error for CollectionError {}

/// A [`Result`] with the error type being a [`DataCollectionError`].
pub(crate) type CollectionResult<T> = Result<T, CollectionError>;

impl From<std::io::Error> for CollectionError {
    fn from(err: std::io::Error) -> Self {
        Self::General(err.into())
    }
}

impl From<&'static str> for CollectionError {
    fn from(msg: &'static str) -> Self {
        Self::General(anyhow!(msg))
    }
}

use std::{fs, path::Path};

/// Whether the temperature should *actually* be read during enumeration.
/// Will return false if the state is not D0/unknown, or if it does not support
/// `device/power_state`.
///
/// `path` is a path to the device itself (e.g.
/// `/sys/class/hwmon/hwmon1/device`).
#[inline]
pub fn is_device_awake(device: &Path) -> bool {
    // Whether the temperature should *actually* be read during enumeration.
    // Set to false if the device is in ACPI D3cold.
    // Documented at https://www.kernel.org/doc/Documentation/ABI/testing/sysfs-devices-power_state
    let power_state = device.join("power_state");
    if power_state.exists() {
        if let Ok(state) = fs::read_to_string(power_state) {
            let state = state.trim();
            // The zenpower3 kernel module (incorrectly?) reports "unknown", causing this
            // check to fail and temperatures to appear as zero instead of
            // having the file not exist.
            //
            // Their self-hosted git instance has disabled sign up, so this bug can't be
            // reported either.
            state == "D0" || state == "unknown"
        } else {
            true
        }
    } else {
        true
    }
}

//! Memory data collection.

use std::num::NonZeroU64;

pub(crate) use self::sysinfo::get_ram_usage;

pub mod sysinfo;

cfg_if::cfg_if! {
    if #[cfg(target_os = "windows")] {
        mod windows;
        pub(crate) use self::windows::get_swap_usage;
    } else {
        pub(crate) use self::sysinfo::{get_cache_usage, get_swap_usage};
    }
}

#[cfg(feature = "zfs")]
pub mod arc;

#[derive(Debug, Clone)]
pub struct MemData {
    pub used_bytes: u64,
    pub total_bytes: NonZeroU64,
}

impl MemData {
    /// Return the use percentage.
    #[inline]
    pub fn percentage(&self) -> f64 {
        let used = self.used_bytes as f64;
        let total = self.total_bytes.get() as f64;

        used / total * 100.0
    }
}

#[cfg(all(feature = "zfs", any(target_os = "linux", target_os = "freebsd")))]
use super::MemData;
#[cfg(all(feature = "zfs", any(target_os = "linux", target_os = "freebsd")))]
/// Return ARC usage.
pub(crate) fn get_arc_usage() -> Option<(MemData, u64)> {
    use std::num::NonZeroU64;

    let (mem_total, mem_used, mem_min) = {
        cfg_if::cfg_if! {
            if #[cfg(target_os = "linux")] {
                // TODO: [OPT] is this efficient?
                use std::fs::read_to_string;
                if let Ok(arc_stats) = read_to_string("/proc/spl/kstat/zfs/arcstats") {
                    let mut mem_arc = 0;
                    let mut mem_total = 0;
                    let mut mem_min = 0;
                    let mut zfs_keys_read: u8 = 0;
                    const ZFS_KEYS_NEEDED: u8 = 3;

                    for line in arc_stats.lines() {
                        if let Some((label, value)) = line.split_once(' ') {
                            let to_write = match label {
                                "size" => &mut mem_arc,
                                "c_max" => &mut mem_total,
                                "c_min" => &mut mem_min,
                                _ => {
                                    continue;
                                }
                            };

                            if let Some((_type, number)) = value.trim_start().rsplit_once(' ') {
                                // Parse the value, remember it's in bytes!
                                if let Ok(number) = number.parse::<u64>() {
                                    *to_write = number;
                                    // We only need a few keys, so we can bail early.
                                    zfs_keys_read += 1;
                                    if zfs_keys_read == ZFS_KEYS_NEEDED {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    (mem_total, mem_arc, mem_min)
                } else {
                    (0, 0, 0)
                }
            } else if #[cfg(target_os = "freebsd")] {
                use sysctl::Sysctl;
                if let (Ok(mem_arc_value), Ok(mem_sys_value), Ok(mem_min_value)) = (
                    sysctl::Ctl::new("kstat.zfs.misc.arcstats.size"),
                    sysctl::Ctl::new("kstat.zfs.misc.arcstats.c_max"),
                    sysctl::Ctl::new("kstat.zfs.misc.arcstats.c_min"),
                ) {
                    if let (Ok(sysctl::CtlValue::U64(arc)), Ok(sysctl::CtlValue::U64(mem)), Ok(sysctl::CtlValue::U64(min))) =
                    (mem_arc_value.value(), mem_sys_value.value(), mem_min_value.value())
                    {
                        (mem, arc, min)
                    } else {
                        (0, 0, 0)
                    }
                } else {
                    (0, 0, 0)
                }
            } else {
                (0, 0, 0)
            }
        }
    };

    NonZeroU64::new(mem_total).map(|total_bytes| {
        (
            MemData {
                total_bytes,
                used_bytes: mem_used,
            },
            mem_min,
        )
    })
}

//! Collecting memory data using sysinfo.

use std::num::NonZeroU64;

use sysinfo::System;

use crate::collection::memory::MemData;

#[inline]
fn get_usage(used: u64, total: u64) -> Option<MemData> {
    NonZeroU64::new(total).map(|total_bytes| MemData {
        total_bytes,
        used_bytes: used,
    })
}

/// Returns RAM usage.
pub(crate) fn get_ram_usage(sys: &System) -> Option<MemData> {
    get_usage(sys.used_memory(), sys.total_memory())
}

/// Returns SWAP usage.
#[cfg(not(target_os = "windows"))]
pub(crate) fn get_swap_usage(sys: &System) -> Option<MemData> {
    get_usage(sys.used_swap(), sys.total_swap())
}

/// Returns cache usage. sysinfo has no way to do this directly but it should
/// equal the difference between the available and free memory. Free memory is
/// defined as memory not containing any data, which means cache and buffer
/// memory are not "free". Available memory is defined as memory able
/// to be allocated by processes, which includes cache and buffer memory. On
/// Windows, this will always be 0. For more information, see [docs](https://docs.rs/sysinfo/latest/sysinfo/struct.System.html#method.available_memory)
/// and [memory explanation](https://askubuntu.com/questions/867068/what-is-available-memory-while-using-free-command)
#[cfg(not(target_os = "windows"))]
pub(crate) fn get_cache_usage(sys: &System) -> Option<MemData> {
    let mem_used = sys.available_memory().saturating_sub(sys.free_memory());
    let mem_total = sys.total_memory();

    get_usage(mem_used, mem_total)
}

use std::{mem::zeroed, num::NonZeroU64};

use sysinfo::System;
use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Performance::{
            PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW,
            PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue, PdhOpenQueryW,
            PdhRemoveCounter,
        },
    },
    core::w,
};

use crate::collection::memory::MemData;

/// Get swap memory usage on Windows. This does it by using checking Windows'
/// performance counters. This is based on the technique done by psutil [here](https://github.com/giampaolo/psutil/pull/2160).
///
/// Also see:
/// - <https://github.com/GuillaumeGomez/sysinfo/blob/master/src/windows/system.rs>
/// - <https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-performance_information>
/// - <https://en.wikipedia.org/wiki/Commit_charge>.
/// - <https://github.com/giampaolo/psutil/issues/2431>
/// - <https://github.com/oshi/oshi/issues/1175>
/// - <https://github.com/oshi/oshi/issues/1182>
pub(crate) fn get_swap_usage(sys: &System) -> Option<MemData> {
    let total_bytes = NonZeroU64::new(sys.total_swap())?;

    // See https://kennykerr.ca/rust-getting-started/string-tutorial.html
    let query = w!("\\Paging File(_Total)\\% Usage");

    // SAFETY: Hits a few Windows APIs; this should be safe as we check each step,
    // and we clean up at the end.
    unsafe {
        let mut query_handle: PDH_HQUERY = zeroed();
        let mut counter_handle: PDH_HCOUNTER = zeroed();
        let mut counter_value: PDH_FMT_COUNTERVALUE = zeroed();

        if PdhOpenQueryW(None, 0, &mut query_handle) != ERROR_SUCCESS.0 {
            return None;
        }

        if PdhAddEnglishCounterW(query_handle, query, 0, &mut counter_handle) != ERROR_SUCCESS.0 {
            return None;
        }

        // May fail if swap is disabled.
        if PdhCollectQueryData(query_handle) != ERROR_SUCCESS.0 {
            return None;
        }

        if PdhGetFormattedCounterValue(counter_handle, PDH_FMT_DOUBLE, None, &mut counter_value)
            != ERROR_SUCCESS.0
        {
            // If we fail, still clean up.
            PdhCloseQuery(query_handle);
            return None;
        }

        let use_percentage = counter_value.Anonymous.doubleValue;

        // Cleanup.
        PdhRemoveCounter(counter_handle);
        PdhCloseQuery(query_handle);

        let used_bytes = (total_bytes.get() as f64 / 100.0 * use_percentage) as u64;
        Some(MemData {
            used_bytes,
            total_bytes,
        })
    }
}

#[cfg(all(target_os = "windows", test))]
mod tests {
    use sysinfo::{MemoryRefreshKind, RefreshKind};

    use super::*;

    #[test]
    fn test_windows_get_swap_usage() {
        let sys = System::new_with_specifics(
            RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_swap()),
        );

        let swap_usage = get_swap_usage(&sys);
        if sys.total_swap() > 0 {
            // Not sure if we can guarantee this to always pass on a machine, so I'll just
            // print out.
            println!("swap: {swap_usage:?}");
        } else {
            println!("No swap, skipping.");
        }
    }
}

//! Data collection for network usage/IO.

pub mod sysinfo;
pub use self::sysinfo::*;

#[derive(Default, Clone, Debug)]
/// All units in bits.
pub struct NetworkHarvest {
    pub rx: u64,
    pub tx: u64,
    pub total_rx: u64,
    pub total_tx: u64,
    pub rx_packets: u64,
    pub tx_packets: u64,
    pub total_rx_packets: u64,
    pub total_tx_packets: u64,
}

impl NetworkHarvest {
    pub fn first_run_cleanup(&mut self) {
        self.rx = 0;
        self.tx = 0;
    }
}

//! Gets network data via sysinfo.

use std::time::Instant;

use sysinfo::Networks;

use super::NetworkHarvest;
use crate::app::filter::Filter;

// TODO: Eventually make it so that this thing also takes individual usage into
// account, so we can show per-interface!
pub fn get_network_data(
    networks: &Networks, prev_net_access_time: Instant, prev_net_rx: &mut u64,
    prev_net_tx: &mut u64, prev_net_rx_packets: &mut u64, prev_net_tx_packets: &mut u64,
    curr_time: Instant, filter: &Option<Filter>,
) -> NetworkHarvest {
    let mut total_rx: u64 = 0;
    let mut total_tx: u64 = 0;
    let mut total_rx_packets: u64 = 0;
    let mut total_tx_packets: u64 = 0;

    for (name, network) in networks {
        let to_keep = if let Some(filter) = filter {
            filter.should_keep(name)
        } else {
            true
        };

        if to_keep {
            total_rx += network.total_received() * 8;
            total_tx += network.total_transmitted() * 8;
            total_rx_packets += network.total_packets_received();
            total_tx_packets += network.total_packets_transmitted();
        }
    }

    let elapsed_time = curr_time.duration_since(prev_net_access_time).as_secs_f64();

    let (rx, tx, rx_packets, tx_packets) = if elapsed_time == 0.0 {
        (0, 0, 0, 0)
    } else {
        (
            ((total_rx.saturating_sub(*prev_net_rx)) as f64 / elapsed_time) as u64,
            ((total_tx.saturating_sub(*prev_net_tx)) as f64 / elapsed_time) as u64,
            ((total_rx_packets.saturating_sub(*prev_net_rx_packets)) as f64 / elapsed_time) as u64,
            ((total_tx_packets.saturating_sub(*prev_net_tx_packets)) as f64 / elapsed_time) as u64,
        )
    };

    *prev_net_rx = total_rx;
    *prev_net_tx = total_tx;
    *prev_net_rx_packets = total_rx_packets;
    *prev_net_tx_packets = total_tx_packets;
    NetworkHarvest {
        rx,
        tx,
        total_rx,
        total_tx,
        rx_packets,
        tx_packets,
        total_rx_packets,
        total_tx_packets,
    }
}

use std::{num::NonZeroU64, sync::OnceLock};

use nvml_wrapper::{
    Nvml, enum_wrappers::device::TemperatureSensor, enums::device::UsedGpuMemory, error::NvmlError,
};

use crate::{
    app::{filter::Filter, layout_manager::UsedWidgets},
    collection::{memory::MemData, processes::Pid, temperature::TempSensorData},
    utils::int_hash::IntHashMap,
};

pub static NVML_DATA: OnceLock<Result<Nvml, NvmlError>> = OnceLock::new();

pub struct GpusData {
    pub memory: Option<Vec<(String, MemData)>>,
    pub temperature: Option<Vec<TempSensorData>>,
    pub procs: Option<(u64, Vec<IntHashMap<Pid, (u64, u32)>>)>,
}

/// Wrapper around Nvml::init
///
/// On Linux, if `Nvml::init()` fails, this function attempts to explicitly load
/// the library from `libnvidia-ml.so.1`. On other platforms, it simply calls
/// `Nvml::init`.
///
/// This is a workaround until https://github.com/Cldfire/nvml-wrapper/pull/63 is accepted.
/// Then, we can go back to calling `Nvml::init` directly on all platforms.
fn init_nvml() -> Result<Nvml, NvmlError> {
    #[cfg(not(target_os = "linux"))]
    {
        Nvml::init()
    }
    #[cfg(target_os = "linux")]
    {
        match Nvml::init() {
            Ok(nvml) => Ok(nvml),
            Err(_) => Nvml::builder()
                .lib_path(std::ffi::OsStr::new("libnvidia-ml.so.1"))
                .init(),
        }
    }
}

/// Returns the GPU data from NVIDIA cards.
#[inline]
pub fn get_nvidia_vecs(
    filter: &Option<Filter>, widgets_to_harvest: &UsedWidgets,
) -> Option<GpusData> {
    if let Ok(nvml) = NVML_DATA.get_or_init(init_nvml) {
        if let Ok(num_gpu) = nvml.device_count() {
            let mut temp_vec = Vec::with_capacity(num_gpu as usize);
            let mut mem_vec = Vec::with_capacity(num_gpu as usize);
            let mut proc_vec = Vec::with_capacity(num_gpu as usize);
            let mut total_mem = 0;

            for i in 0..num_gpu {
                if let Ok(device) = nvml.device_by_index(i) {
                    if let Ok(name) = device.name() {
                        if widgets_to_harvest.use_mem {
                            if let Ok(mem) = device.memory_info() {
                                if let Some(total_bytes) = NonZeroU64::new(mem.total) {
                                    mem_vec.push((
                                        name.clone(),
                                        MemData {
                                            total_bytes,
                                            used_bytes: mem.used,
                                        },
                                    ));
                                }
                            }
                        }

                        if widgets_to_harvest.use_temp
                            && Filter::optional_should_keep(filter, &name)
                        {
                            if let Ok(temperature) = device.temperature(TemperatureSensor::Gpu) {
                                temp_vec.push(TempSensorData {
                                    name,
                                    temperature: Some(temperature as f32),
                                });
                            } else {
                                temp_vec.push(TempSensorData {
                                    name,
                                    temperature: None,
                                });
                            }
                        }
                    }

                    if widgets_to_harvest.use_proc {
                        let mut procs = IntHashMap::default();

                        if let Ok(gpu_procs) = device.process_utilization_stats(None) {
                            for proc in gpu_procs {
                                let pid = proc.pid as Pid;
                                let gpu_util = proc.sm_util + proc.enc_util + proc.dec_util;
                                procs.insert(pid, (0, gpu_util));
                            }
                        }

                        if let Ok(compute_procs) = device.running_compute_processes() {
                            for proc in compute_procs {
                                let pid = proc.pid as Pid;
                                let gpu_mem = match proc.used_gpu_memory {
                                    UsedGpuMemory::Used(val) => val,
                                    UsedGpuMemory::Unavailable => 0,
                                };
                                if let Some(prev) = procs.get(&pid) {
                                    procs.insert(pid, (gpu_mem, prev.1));
                                } else {
                                    procs.insert(pid, (gpu_mem, 0));
                                }
                            }
                        }

                        // Use the legacy API too but prefer newer API results
                        if let Ok(graphics_procs) = device.running_graphics_processes_v2() {
                            for proc in graphics_procs {
                                let pid = proc.pid as Pid;
                                let gpu_mem = match proc.used_gpu_memory {
                                    UsedGpuMemory::Used(val) => val,
                                    UsedGpuMemory::Unavailable => 0,
                                };
                                if let Some(prev) = procs.get(&pid) {
                                    procs.insert(pid, (gpu_mem, prev.1));
                                } else {
                                    procs.insert(pid, (gpu_mem, 0));
                                }
                            }
                        }

                        if let Ok(graphics_procs) = device.running_graphics_processes() {
                            for proc in graphics_procs {
                                let pid = proc.pid as Pid;
                                let gpu_mem = match proc.used_gpu_memory {
                                    UsedGpuMemory::Used(val) => val,
                                    UsedGpuMemory::Unavailable => 0,
                                };
                                if let Some(prev) = procs.get(&pid) {
                                    procs.insert(pid, (gpu_mem, prev.1));
                                } else {
                                    procs.insert(pid, (gpu_mem, 0));
                                }
                            }
                        }

                        if !procs.is_empty() {
                            proc_vec.push(procs);
                        }

                        // running total for proc %
                        if let Ok(mem) = device.memory_info() {
                            total_mem += mem.total;
                        }
                    }
                }
            }

            Some(GpusData {
                memory: if !mem_vec.is_empty() {
                    Some(mem_vec)
                } else {
                    None
                },
                temperature: if !temp_vec.is_empty() {
                    Some(temp_vec)
                } else {
                    None
                },
                procs: if !proc_vec.is_empty() {
                    Some((total_mem, proc_vec))
                } else {
                    None
                },
            })
        } else {
            None
        }
    } else {
        None
    }
}

//! Data collection for processes.
//!
//! For Linux, this is handled by a custom set of functions.
//! For Windows, macOS, FreeBSD, Android, and Linux, this is handled by sysinfo.

use cfg_if::cfg_if;
use sysinfo::ProcessStatus;

cfg_if! {
    if #[cfg(target_os = "linux")] {
        pub mod linux;
        pub use self::linux::*;
    } else if #[cfg(target_os = "macos")] {
        pub mod macos;
        pub(crate) use self::macos::*;
    } else if #[cfg(target_os = "windows")] {
        pub mod windows;
        pub use self::windows::*;
    } else if #[cfg(target_os = "freebsd")] {
        pub mod freebsd;
        pub(crate) use self::freebsd::*;
    } else if #[cfg(unix)] {
        pub(crate) struct GenericProcessExt;
        impl UnixProcessExt for GenericProcessExt {}
    }
}

cfg_if! {
    if #[cfg(unix)] {
        pub mod unix;
        pub use self::unix::*;
    }
}

use std::{sync::Arc, time::Duration};

use super::{DataCollector, error::CollectionResult};

cfg_if! {
    if #[cfg(target_family = "windows")] {
        /// A Windows process ID.
        pub type Pid = usize;
    } else if #[cfg(unix)] {
        /// A UNIX process ID.
        pub type Pid = libc::pid_t;
    }
}

pub type Bytes = u64;

#[cfg(target_os = "linux")]
/// The process entry "type".
#[derive(Debug, Clone, Copy, Default)]
pub enum ProcessType {
    /// A regular user process.
    #[default]
    Regular,

    /// A kernel process.
    Kernel,

    /// A thread spawned by a regular user process.
    ProcessThread,
}

#[cfg(target_os = "linux")]
impl ProcessType {
    /// Returns `true` if this is a thread.
    pub fn is_thread(&self) -> bool {
        matches!(self, Self::ProcessThread)
    }

    /// Returns `true` if this is a kernel process.
    pub fn is_kernel(&self) -> bool {
        matches!(self, Self::Kernel)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProcessHarvest {
    /// The pid of the process.
    pub pid: Pid,

    /// The parent PID of the process. A `parent_pid` of 0 is usually the root.
    pub parent_pid: Option<Pid>,

    /// CPU usage as a percentage.
    pub cpu_usage_percent: f32,

    /// Memory usage as a percentage.
    ///
    /// TODO: Maybe calculate this on usage? Store the total mem along with the
    /// vector of results.
    pub mem_usage_percent: f32,

    /// Memory usage as bytes.
    pub mem_usage: Bytes,

    /// Virtual memory.
    pub virtual_mem: Bytes,

    /// The name of the process.
    pub name: String,

    /// The exact command for the process.
    pub command: String,

    /// Bytes read per second.
    pub read_per_sec: Bytes,

    /// Bytes written per second.
    pub write_per_sec: Bytes,

    /// The total number of bytes read by the process.
    pub total_read: Bytes,

    /// The total number of bytes written by the process.
    pub total_write: Bytes,

    /// The current state of the process (e.g. zombie, asleep).
    pub process_state: (&'static str, char),

    /// Cumulative process uptime.
    pub time: Duration,

    /// This is the *effective* user ID of the process. This is only used on
    /// Unix platforms.
    #[cfg(unix)]
    pub uid: Option<libc::uid_t>,

    /// This is the process' user.
    pub user: Option<Arc<str>>,

    /// Gpu memory usage as bytes.
    #[cfg(feature = "gpu")]
    pub gpu_mem: u64,

    /// Gpu memory usage as percentage.
    ///
    /// TODO: Maybe calculate this on usage? Store the total GPU mem along with
    /// the vector of results.
    #[cfg(feature = "gpu")]
    pub gpu_mem_percent: f32,

    /// Gpu utilization as a percentage.
    #[cfg(feature = "gpu")]
    pub gpu_util: u32,

    /// The process entry "type".
    #[cfg(target_os = "linux")]
    pub process_type: ProcessType,

    /// The nice value (user-settable scheduling hint).
    #[cfg(unix)]
    pub nice: i32,

    /// The kernel scheduling priority.
    pub priority: i32,
    // TODO: Additional fields
    // pub rss_kb: u64,
    // pub virt_kb: u64,
}

impl DataCollector {
    pub(crate) fn get_processes(&mut self) -> CollectionResult<Vec<ProcessHarvest>> {
        cfg_if! {
            if #[cfg(target_os = "linux")] {
                let time_diff = self.data.collection_time
                    .duration_since(self.last_collection_time)
                    .as_secs();

                linux_process_data(
                    self,
                    time_diff,
                )
            } else if #[cfg(any(target_os = "freebsd", target_os = "macos", target_os = "windows", target_os = "android", target_os = "ios"))] {
                sysinfo_process_data(self)
            } else {
                Err(crate::collection::error::CollectionError::Unsupported)
            }
        }
    }
}

/// Pulled from [`ProcessStatus::to_string`] to avoid an alloc.
pub(super) fn process_status_str(status: ProcessStatus) -> &'static str {
    cfg_if::cfg_if! {
        if #[cfg(target_os = "linux")] {
            match status {
                ProcessStatus::Idle => "Idle",
                ProcessStatus::Run => "Runnable",
                ProcessStatus::Sleep => "Sleeping",
                ProcessStatus::Stop => "Stopped",
                ProcessStatus::Zombie => "Zombie",
                ProcessStatus::Tracing => "Tracing",
                ProcessStatus::Dead => "Dead",
                ProcessStatus::Wakekill => "Wakekill",
                ProcessStatus::Waking => "Waking",
                ProcessStatus::Parked => "Parked",
                ProcessStatus::UninterruptibleDiskSleep => "UninterruptibleDiskSleep",
                _ => "Unknown",
            }
        } else if #[cfg(target_os = "windows")] {
            match status {
                ProcessStatus::Run => "Runnable",
                _ => "Unknown",
            }
        } else if #[cfg(target_os = "macos")] {
            match status {
                ProcessStatus::Idle => "Idle",
                ProcessStatus::Run => "Runnable",
                ProcessStatus::Sleep => "Sleeping",
                ProcessStatus::Stop => "Stopped",
                ProcessStatus::Zombie => "Zombie",
                _ => "Unknown",
            }
        } else if #[cfg(target_os = "freebsd")] {
            match status {
                ProcessStatus::Idle => "Idle",
                ProcessStatus::Run => "Runnable",
                ProcessStatus::Sleep => "Sleeping",
                ProcessStatus::Stop => "Stopped",
                ProcessStatus::Zombie => "Zombie",
                ProcessStatus::Dead => "Dead",
                ProcessStatus::LockBlocked => "LockBlocked",
                _ => "Unknown",
            }
        } else {
            "Unknown"
        }
    }
}

//! Process data collection for FreeBSD.  Uses sysinfo.

use std::{io, process::Command};

use serde::{Deserialize, Deserializer};

use crate::{
    collection::{Pid, deserialize_xo, processes::UnixProcessExt},
    utils::int_hash::IntHashMap,
};

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "kebab-case")]
struct ProcessInformation {
    process: Vec<ProcessRow>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "kebab-case")]
struct ProcessRow {
    #[serde(deserialize_with = "pid")]
    pid: i32,
    #[serde(deserialize_with = "percent_cpu")]
    percent_cpu: f32,
}

pub(crate) struct FreeBSDProcessExt;

impl UnixProcessExt for FreeBSDProcessExt {
    #[inline]
    fn has_backup_proc_cpu_fn() -> bool {
        true
    }

    fn backup_proc_cpu(pids: &[Pid]) -> io::Result<IntHashMap<Pid, f32>> {
        if pids.is_empty() {
            return Ok(IntHashMap::default());
        }

        let output = Command::new("ps")
            .args(["--libxo", "json", "-o", "pid,pcpu", "-p"])
            .args(pids.iter().map(i32::to_string))
            .output()?;

        deserialize_xo("process-information", &output.stdout).map(
            |process_info: ProcessInformation| {
                process_info
                    .process
                    .into_iter()
                    .map(|row| (row.pid, row.percent_cpu))
                    .collect()
            },
        )
    }
}

fn pid<'de, D>(deserializer: D) -> Result<i32, D::Error>
where
    D: Deserializer<'de>,
{
    let s = String::deserialize(deserializer)?;
    s.parse().map_err(serde::de::Error::custom)
}

fn percent_cpu<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: Deserializer<'de>,
{
    let s = String::deserialize(deserializer)?;
    s.parse().map_err(serde::de::Error::custom)
}

//! Process data collection for Linux.

mod process;

use std::{
    fs::{self, File},
    io::{BufRead, BufReader},
    time::Duration,
};

use concat_string::concat_string;
use itertools::Itertools;
use process::*;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use sysinfo::ProcessStatus;

use super::{Pid, ProcessHarvest, UserTable, process_status_str};
use crate::collection::{DataCollector, error::CollectionResult, processes::ProcessType};

/// Maximum character length of a `/proc/<PID>/stat` process name (the length is
/// 16, but this includes a null terminator).
///
/// If it's equal or greater, then we instead refer to the command for the name.
const MAX_STAT_NAME_LEN: usize = 15;

#[derive(Debug, Clone, Default)]
pub struct PrevProcDetails {
    total_read_bytes: u64,
    total_write_bytes: u64,
    cpu_time: u64,
}

/// Given `/proc/stat` file contents, determine the idle and non-idle values of
/// the CPU used to calculate CPU usage.
fn fetch_cpu_usage(line: &str) -> (f64, f64) {
    /// Converts a `Option<&str>` value to an f64. If it fails to parse or is
    /// `None`, it will return `0_f64`.
    fn str_to_f64(val: Option<&str>) -> f64 {
        val.and_then(|v| v.parse::<f64>().ok()).unwrap_or(0_f64)
    }

    let mut val = line.split_whitespace();
    let user = str_to_f64(val.next());
    let nice: f64 = str_to_f64(val.next());
    let system: f64 = str_to_f64(val.next());
    let idle: f64 = str_to_f64(val.next());
    let iowait: f64 = str_to_f64(val.next());
    let irq: f64 = str_to_f64(val.next());
    let softirq: f64 = str_to_f64(val.next());
    let steal: f64 = str_to_f64(val.next());

    // Note we do not get guest/guest_nice, as they are calculated as part of
    // user/nice respectively See https://github.com/htop-dev/htop/blob/main/linux/LinuxProcessList.c
    let idle = idle + iowait;
    let non_idle = user + nice + system + irq + softirq + steal;

    (idle, non_idle)
}

struct CpuUsage {
    /// Difference between the total delta and the idle delta.
    cpu_usage: f64,

    /// Overall CPU usage as a fraction.
    cpu_fraction: f64,
}

fn cpu_usage_calculation(
    prev_idle: &mut f64, prev_non_idle: &mut f64,
) -> CollectionResult<CpuUsage> {
    let (idle, non_idle) = {
        // From SO answer: https://stackoverflow.com/a/23376195
        let first_line = {
            // We just need a single line from this file. Read it and return it.
            let mut reader = BufReader::new(File::open("/proc/stat")?);
            let mut buffer = String::new();
            reader.read_line(&mut buffer)?;

            buffer
        };

        fetch_cpu_usage(&first_line)
    };

    let total = idle + non_idle;
    let prev_total = *prev_idle + *prev_non_idle;

    let total_delta = total - prev_total;
    let idle_delta = idle - *prev_idle;

    *prev_idle = idle;
    *prev_non_idle = non_idle;

    // TODO: Should these return errors instead?
    let cpu_usage = if total_delta - idle_delta != 0.0 {
        total_delta - idle_delta
    } else {
        1.0
    };

    let cpu_fraction = if total_delta != 0.0 {
        cpu_usage / total_delta
    } else {
        0.0
    };

    Ok(CpuUsage {
        cpu_usage,
        cpu_fraction,
    })
}

/// Returns the usage and a new set of process times.
///
/// NB: cpu_fraction should be represented WITHOUT the x100 factor!
fn get_linux_cpu_usage(
    stat: &Stat, cpu_usage: f64, cpu_fraction: f64, prev_proc_times: u64,
    use_current_cpu_total: bool,
) -> (f32, u64) {
    // Based heavily on https://stackoverflow.com/a/23376195 and https://stackoverflow.com/a/1424556
    let new_proc_times = stat.utime + stat.stime;
    let diff = (new_proc_times - prev_proc_times) as f64; // No try_from for u64 -> f64... oh well.

    if cpu_usage == 0.0 {
        (0.0, new_proc_times)
    } else if use_current_cpu_total {
        (((diff / cpu_usage) * 100.0) as f32, new_proc_times)
    } else {
        (
            ((diff / cpu_usage) * 100.0 * cpu_fraction) as f32,
            new_proc_times,
        )
    }
}

fn read_proc(
    prev_proc: &PrevProcDetails, process: Process, args: ReadProcArgs, user_table: &mut UserTable,
    thread_parent: Option<Pid>,
) -> CollectionResult<(ProcessHarvest, u64)> {
    let Process {
        pid: _pid,
        uid,
        stat,
        io,
        cmdline,
    } = process;

    let ReadProcArgs {
        use_current_cpu_total,
        cpu_usage,
        cpu_fraction,
        total_memory,
        time_difference_in_secs,
        system_uptime,
        get_process_threads: _,
    } = args;

    let process_state_char = stat.state;
    let process_state = (
        process_status_str(ProcessStatus::from(process_state_char)),
        process_state_char,
    );
    let (cpu_usage_percent, new_process_times) = get_linux_cpu_usage(
        &stat,
        cpu_usage,
        cpu_fraction,
        prev_proc.cpu_time,
        use_current_cpu_total,
    );

    let (parent_pid, process_type) = if let Some(thread_parent) = thread_parent {
        (Some(thread_parent), ProcessType::ProcessThread)
    } else if stat.is_kernel_thread {
        (Some(stat.ppid), ProcessType::Kernel)
    } else {
        (Some(stat.ppid), ProcessType::Regular)
    };

    let mem_usage = stat.rss_bytes();
    let mem_usage_percent = (mem_usage as f64 / total_memory as f64 * 100.0) as f32;
    let virtual_mem = stat.vsize;

    // XXX: This can fail if permission is denied.
    let (total_read, total_write, read_per_sec, write_per_sec) = if let Some(io) = io {
        let total_read = io.read_bytes;
        let total_write = io.write_bytes;
        let prev_total_read = prev_proc.total_read_bytes;
        let prev_total_write = prev_proc.total_write_bytes;

        let read_per_sec = total_read
            .saturating_sub(prev_total_read)
            .checked_div(time_difference_in_secs)
            .unwrap_or(0);

        let write_per_sec = total_write
            .saturating_sub(prev_total_write)
            .checked_div(time_difference_in_secs)
            .unwrap_or(0);

        (total_read, total_write, read_per_sec, write_per_sec)
    } else {
        (0, 0, 0, 0)
    };

    let user = uid.and_then(|uid| user_table.uid_to_username(uid).ok());

    let time = if let Ok(ticks_per_sec) = u32::try_from(rustix::param::clock_ticks_per_second()) {
        if ticks_per_sec == 0 {
            Duration::ZERO
        } else {
            Duration::from_secs(
                system_uptime.saturating_sub(stat.start_time / ticks_per_sec as u64),
            )
        }
    } else {
        Duration::ZERO
    };

    let (command, name) = {
        let comm = stat.comm;
        if let Some(cmdline) = cmdline {
            if cmdline.is_empty() {
                (concat_string!("[", comm, "]"), comm)
            } else {
                // If the comm fits then we'll default to whatever is set.
                // If it doesn't, we need to do some magic to determine what it's
                // supposed to be.

                // TODO: We might want to re-evaluate if we want to do it like this,
                // as it turns out I was dumb and sometimes comm != process name...
                //
                // What we should do is store:
                // - basename (what we're kinda doing now, except we're gating on comm length)
                // - command (full thing)
                // - comm (as a separate thing)
                //
                // Stuff like htop also offers the option to "highlight" basename and comm in
                // command. Might be neat?
                let name = if comm.len() >= MAX_STAT_NAME_LEN {
                    binary_name_from_cmdline(&cmdline)
                } else {
                    comm
                };

                (cmdline, name)
            }
        } else {
            (comm.clone(), comm)
        }
    };

    // We have moved command processing here.
    // SAFETY: We are only replacing a single char (NUL) with another single char
    // (space).

    let mut command = command;
    let buf_mut = unsafe { command.as_mut_vec() };

    for byte in buf_mut {
        if *byte == 0 {
            const SPACE: u8 = ' '.to_ascii_lowercase() as u8;
            *byte = SPACE;
        }
    }

    Ok((
        ProcessHarvest {
            pid: process.pid,
            parent_pid,
            cpu_usage_percent,
            mem_usage_percent,
            mem_usage,
            virtual_mem,
            name,
            command,
            read_per_sec,
            write_per_sec,
            total_read,
            total_write,
            process_state,
            uid,
            user,
            time,
            #[cfg(feature = "gpu")]
            gpu_mem: 0,
            #[cfg(feature = "gpu")]
            gpu_mem_percent: 0.0,
            #[cfg(feature = "gpu")]
            gpu_util: 0,
            process_type,
            #[cfg(unix)]
            nice: stat.nice,
            priority: stat.priority,
        },
        new_process_times,
    ))
}

/// We follow something similar to how htop does it to identify a valid name
/// based on the cmdline.
/// - https://github.com/htop-dev/htop/blob/bcb18ef82269c68d54a160290e5f8b2e939674ec/Process.c#L268
///   (kinda)
/// - https://github.com/htop-dev/htop/blob/bcb18ef82269c68d54a160290e5f8b2e939674ec/Process.c#L573
///
/// Also note that cmdline is (for us) separated by \0.
fn binary_name_from_cmdline(cmdline: &str) -> String {
    let mut start = 0;
    let mut end = cmdline.len();

    for (i, c) in cmdline.chars().enumerate() {
        if c == '/' {
            start = i + 1;
        } else if c == '\0' || c == ':' {
            end = i;
            break;
        }
    }

    // Bit of a hack to handle cases like "firefox -blah"
    let partial = cmdline.chars().skip(start).take(end - start).join("");
    partial
        .split_once(" -")
        .map(|(name, _)| name.to_string())
        .unwrap_or_else(|| partial.to_string())
}

pub(crate) struct PrevProc<'a> {
    pub prev_idle: &'a mut f64,
    pub prev_non_idle: &'a mut f64,
}

pub(crate) struct ProcHarvestOptions {
    pub use_current_cpu_total: bool,
    pub unnormalized_cpu: bool,
    pub get_process_threads: bool,
}

fn is_str_numeric(s: &str) -> bool {
    s.chars().all(|c| c.is_ascii_digit())
}

/// General args to keep around for reading proc data.
#[derive(Copy, Clone)]
pub(crate) struct ReadProcArgs {
    pub use_current_cpu_total: bool,
    pub cpu_usage: f64,
    pub cpu_fraction: f64,
    pub total_memory: u64,
    pub time_difference_in_secs: u64,
    pub system_uptime: u64,
    pub get_process_threads: bool,
}

pub(crate) fn linux_process_data(
    collector: &mut DataCollector, time_difference_in_secs: u64,
) -> CollectionResult<Vec<ProcessHarvest>> {
    let total_memory = collector.total_memory();
    let prev_proc = PrevProc {
        prev_idle: &mut collector.prev_idle,
        prev_non_idle: &mut collector.prev_non_idle,
    };
    let proc_harvest_options = ProcHarvestOptions {
        use_current_cpu_total: collector.use_current_cpu_total,
        unnormalized_cpu: collector.unnormalized_cpu,
        get_process_threads: collector.get_process_threads,
    };
    let prev_process_details = &mut collector.prev_process_details;
    let user_table = &mut collector.user_table;

    let ProcHarvestOptions {
        use_current_cpu_total,
        unnormalized_cpu,
        get_process_threads: get_threads,
    } = proc_harvest_options;

    let PrevProc {
        prev_idle,
        prev_non_idle,
    } = prev_proc;

    // TODO: [PROC THREADS] Add threads

    let CpuUsage {
        mut cpu_usage,
        cpu_fraction,
    } = cpu_usage_calculation(prev_idle, prev_non_idle)?;

    if unnormalized_cpu {
        let num_processors = collector.sys.system.cpus().len() as f64;

        // Note we *divide* here because the later calculation divides `cpu_usage` - in
        // effect, multiplying over the number of cores.
        cpu_usage /= num_processors;
    }

    // TODO: Could maybe use a double buffer hashmap to avoid allocating this each
    // time? e.g. we swap which is prev and which is new.
    let mut seen_pids: HashSet<Pid> = HashSet::default();

    // Note this will only return PIDs of _processes_, not threads. You can get
    // those from /proc/<PID>/task though.
    let pids = fs::read_dir("/proc")?.flatten().filter_map(|dir| {
        // Need to filter out non-PID entries.
        if is_str_numeric(dir.file_name().to_string_lossy().trim()) {
            Some(dir.path())
        } else {
            None
        }
    });

    let args = ReadProcArgs {
        use_current_cpu_total,
        cpu_usage,
        cpu_fraction,
        total_memory,
        time_difference_in_secs,
        system_uptime: sysinfo::System::uptime(),
        get_process_threads: get_threads,
    };

    // TODO: Maybe pre-allocate these buffers in the future w/ routine cleanup.
    let mut buffer = String::new();
    let mut process_threads_to_check = HashMap::default();

    let mut process_vector: Vec<ProcessHarvest> = pids
        .filter_map(|pid_path| {
            if let Ok((process, threads)) =
                Process::from_path(pid_path, &mut buffer, args.get_process_threads)
            {
                let pid = process.pid;
                let prev_proc_details = prev_process_details.entry(pid).or_default();

                #[cfg_attr(not(feature = "gpu"), expect(unused_mut))]
                if let Ok((mut process_harvest, new_process_times)) =
                    read_proc(prev_proc_details, process, args, user_table, None)
                {
                    #[cfg(feature = "gpu")]
                    if let Some(gpus) = &collector.gpu_pids {
                        gpus.iter().for_each(|gpu| {
                            // add mem/util for all gpus to pid
                            if let Some((mem, util)) = gpu.get(&pid) {
                                process_harvest.gpu_mem += mem;
                                process_harvest.gpu_util += util;
                            }
                        });
                        if let Some(gpu_total_mem) = &collector.gpus_total_mem {
                            process_harvest.gpu_mem_percent =
                                (process_harvest.gpu_mem as f64 / *gpu_total_mem as f64 * 100.0)
                                    as f32;
                        }
                    }

                    prev_proc_details.cpu_time = new_process_times;
                    prev_proc_details.total_read_bytes = process_harvest.total_read;
                    prev_proc_details.total_write_bytes = process_harvest.total_write;

                    if !threads.is_empty() {
                        process_threads_to_check.insert(pid, threads);
                    }

                    seen_pids.insert(pid);
                    return Some(process_harvest);
                }
            }

            None
        })
        .collect();

    // Get thread data.
    for (pid, tid_paths) in process_threads_to_check {
        for tid_path in tid_paths {
            if let Ok((process, _)) = Process::from_path(tid_path, &mut buffer, false) {
                let tid = process.pid;
                let prev_proc_details = prev_process_details.entry(tid).or_default();

                if let Ok((process_harvest, new_process_times)) =
                    read_proc(prev_proc_details, process, args, user_table, Some(pid))
                {
                    prev_proc_details.cpu_time = new_process_times;
                    prev_proc_details.total_read_bytes = process_harvest.total_read;
                    prev_proc_details.total_write_bytes = process_harvest.total_write;

                    seen_pids.insert(tid);
                    process_vector.push(process_harvest);
                }
            }
        }
    }

    // Clean up values we don't care about anymore.
    prev_process_details.retain(|pid, _| seen_pids.contains(pid));

    // Occasional garbage collection.
    if collector.should_run_less_routine_tasks {
        prev_process_details.shrink_to_fit();
    }

    // TODO: This might be more efficient to just separate threads into their own
    // list, but for now this works so it fits with existing code.
    Ok(process_vector)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_proc_cpu_parse() {
        assert_eq!(
            (100_f64, 200_f64),
            fetch_cpu_usage("100 0 100 100"),
            "Failed to properly calculate idle/non-idle for /proc/stat CPU with 4 values"
        );
        assert_eq!(
            (120_f64, 200_f64),
            fetch_cpu_usage("100 0 100 100 20"),
            "Failed to properly calculate idle/non-idle for /proc/stat CPU with 5 values"
        );
        assert_eq!(
            (120_f64, 230_f64),
            fetch_cpu_usage("100 0 100 100 20 30"),
            "Failed to properly calculate idle/non-idle for /proc/stat CPU with 6 values"
        );
        assert_eq!(
            (120_f64, 270_f64),
            fetch_cpu_usage("100 0 100 100 20 30 40"),
            "Failed to properly calculate idle/non-idle for /proc/stat CPU with 7 values"
        );
        assert_eq!(
            (120_f64, 320_f64),
            fetch_cpu_usage("100 0 100 100 20 30 40 50"),
            "Failed to properly calculate idle/non-idle for /proc/stat CPU with 8 values"
        );
        assert_eq!(
            (120_f64, 320_f64),
            fetch_cpu_usage("100 0 100 100 20 30 40 50 100"),
            "Failed to properly calculate idle/non-idle for /proc/stat CPU with 9 values"
        );
        assert_eq!(
            (120_f64, 320_f64),
            fetch_cpu_usage("100 0 100 100 20 30 40 50 100 200"),
            "Failed to properly calculate idle/non-idle for /proc/stat CPU with 10 values"
        );
    }

    #[test]
    fn test_name_from_cmdline() {
        assert_eq!(binary_name_from_cmdline("/usr/bin/btm"), "btm");
        assert_eq!(
            binary_name_from_cmdline("/usr/bin/btm\0--asdf\0--asdf/gkj"),
            "btm"
        );
        assert_eq!(binary_name_from_cmdline("/usr/bin/btm:"), "btm");
        assert_eq!(binary_name_from_cmdline("/usr/bin/b tm"), "b tm");
        assert_eq!(binary_name_from_cmdline("/usr/bin/b tm:"), "b tm");
        assert_eq!(binary_name_from_cmdline("/usr/bin/b tm\0--test"), "b tm");
        assert_eq!(binary_name_from_cmdline("/usr/bin/b tm:\0--test"), "b tm");
        assert_eq!(
            binary_name_from_cmdline("/usr/bin/b t m:\0--\"test thing\""),
            "b t m"
        );
        assert_eq!(
            binary_name_from_cmdline("firefox -contentproc -isForBrowser -prefsHandle 0"),
            "firefox"
        );
        assert_eq!(binary_name_from_cmdline("こんにちは\0"), "こんにちは");
        assert_eq!(
            binary_name_from_cmdline("こんにちは -こんばんは"),
            "こんにちは"
        );
        assert_eq!(
            binary_name_from_cmdline("/usr/bin/こんにちは -こんばんは\0"),
            "こんにちは"
        );
    }
}

//! Linux process code for getting process data via `/proc/`.
//! Based on the [procfs](https://github.com/eminence/procfs) crate.

use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read},
    path::PathBuf,
    sync::OnceLock,
};

use anyhow::anyhow;
use libc::uid_t;
use rustix::{
    fd::OwnedFd,
    fs::{Mode, OFlags},
    path::Arg,
};

use crate::collection::processes::{Pid, linux::is_str_numeric};

static PAGESIZE: OnceLock<u64> = OnceLock::new();

#[inline]
fn next_part<'a>(iter: &mut impl Iterator<Item = &'a str>) -> Result<&'a str, io::Error> {
    iter.next()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))
}

/// A wrapper around the data in `/proc/<PID>/stat`. For documentation, see:
/// - <https://manpages.ubuntu.com/manpages/noble/man5/proc_pid_stat.5.html>
/// - <https://man7.org/linux/man-pages/man5/proc_pid_status.5.html>
///
/// Note this does not necessarily get all fields, only the ones we use in
/// bottom.
pub(crate) struct Stat {
    /// The filename of the executable without parentheses.
    pub comm: String,

    /// The current process state, represented by a char.
    pub state: char,

    /// The parent process PID.
    pub ppid: Pid,

    /// The amount of time this process has been scheduled in user mode in clock
    /// ticks.
    pub utime: u64,

    /// The amount of time this process has been scheduled in kernel mode in
    /// clock ticks.
    pub stime: u64,

    /// The resident set size, or the number of pages the process has in real
    /// memory.
    rss: u64,

    /// The virtual memory size in bytes.
    pub vsize: u64,

    /// The start time of the process, represented in clock ticks.
    pub start_time: u64,

    /// Kernel thread
    pub is_kernel_thread: bool,

    /// The kernel scheduling priority.
    pub priority: i32,

    /// The nice value (user-settable scheduling hint).
    #[cfg(unix)]
    pub nice: i32,
}

impl Stat {
    /// Get process stats from a file; this assumes the file is located at
    /// `/proc/<PID>/stat`. For documentation, see
    /// [here](https://manpages.ubuntu.com/manpages/noble/man5/proc_pid_stat.5.html) as a reference.
    fn from_file(mut f: File, buffer: &mut String) -> anyhow::Result<Stat> {
        // Since this is just one line, we can read it all at once. However, since it
        // (technically) might have non-utf8 characters, we can't just use
        // read_to_string.
        f.read_to_end(unsafe { buffer.as_mut_vec() })?;

        // TODO: Is this needed?
        let line = buffer.trim();

        let (comm, rest) = {
            let start_paren = line
                .find('(')
                .ok_or_else(|| anyhow!("start paren missing"))?;
            let end_paren = line.find(')').ok_or_else(|| anyhow!("end paren missing"))?;

            (
                line[start_paren + 1..end_paren].to_string(),
                &line[end_paren + 2..],
            )
        };

        let mut rest = rest.split(' ');
        let state = next_part(&mut rest)?
            .chars()
            .next()
            .ok_or_else(|| anyhow!("missing state"))?;
        let ppid: Pid = next_part(&mut rest)?.parse()?;

        // Skip 4 fields (pgrp, session, tty_nr, tpgid)
        let mut rest = rest.skip(4);

        // read flags for kernel thread (PF_KTHREAD from include/linux/sched.h)
        let flags: u32 = next_part(&mut rest)?.parse()?;
        let is_kernel_thread: bool = flags & 0x00200000 != 0;

        // Skip 4 fields (minflt, cminflt, majflt, cmajflt)
        let mut rest = rest.skip(4);
        let utime: u64 = next_part(&mut rest)?.parse()?;
        let stime: u64 = next_part(&mut rest)?.parse()?;

        // cutime
        let _ = next_part(&mut rest)?;
        // cstime
        let _ = next_part(&mut rest)?;
        // priority
        let priority: i32 = next_part(&mut rest)?.parse()?;
        // nice
        let nice: i32 = next_part(&mut rest)?.parse()?;
        // num_threads
        let _ = next_part(&mut rest)?;
        // itrealvalue
        let _ = next_part(&mut rest)?;

        let start_time: u64 = next_part(&mut rest)?.parse()?;
        let vsize: u64 = next_part(&mut rest)?.parse()?;
        let rss: u64 = next_part(&mut rest)?.parse()?;

        Ok(Stat {
            comm,
            state,
            ppid,
            utime,
            stime,
            rss,
            vsize,
            start_time,
            is_kernel_thread,
            priority,
            nice,
        })
    }

    /// Returns the Resident Set Size in bytes.
    #[inline]
    pub fn rss_bytes(&self) -> u64 {
        self.rss * PAGESIZE.get_or_init(|| rustix::param::page_size() as u64)
    }
}

/// A wrapper around the data in `/proc/<PID>/io`.
///
/// Note this does not necessarily get all fields, only the ones we use in
/// bottom.
pub(crate) struct Io {
    pub read_bytes: u64,
    pub write_bytes: u64,
}

impl Io {
    #[inline]
    fn from_file(f: File, buffer: &mut String) -> anyhow::Result<Io> {
        const NUM_FIELDS: u16 = 0; // Make sure to update this if you want more fields!
        enum Fields {
            ReadBytes,
            WriteBytes,
        }

        let mut read_fields = 0;
        let mut reader = BufReader::new(f);

        let mut read_bytes = 0;
        let mut write_bytes = 0;

        // This saves us from doing a string allocation on each iteration compared to
        // `lines()`.
        while let Ok(bytes) = reader.read_line(buffer) {
            if bytes > 0 {
                if buffer.is_empty() {
                    // Empty, no need to clear.
                    continue;
                }

                let mut parts = buffer.split_whitespace();

                if let Some(field) = parts.next() {
                    let curr_field = match field {
                        "read_bytes:" => Fields::ReadBytes,
                        "write_bytes:" => Fields::WriteBytes,
                        _ => {
                            buffer.clear();
                            continue;
                        }
                    };

                    if let Some(value) = parts.next() {
                        let value = value.parse::<u64>()?;
                        match curr_field {
                            Fields::ReadBytes => {
                                read_bytes = value;
                                read_fields += 1;
                            }
                            Fields::WriteBytes => {
                                write_bytes = value;
                                read_fields += 1;
                            }
                        }
                    }
                }

                // Quick short circuit if we have already read all the required fields.
                if read_fields == NUM_FIELDS {
                    break;
                }

                buffer.clear();
            } else {
                break;
            }
        }

        Ok(Io {
            read_bytes,
            write_bytes,
        })
    }
}

/// A wrapper around a Linux process operations in `/proc/<PID>`.
///
/// Core documentation based on [proc's manpages](https://man7.org/linux/man-pages/man5/proc.5.html).
pub(crate) struct Process {
    pub pid: Pid,
    pub uid: Option<uid_t>,
    pub stat: Stat,
    pub io: Option<Io>,
    pub cmdline: Option<String>,
}

#[inline]
fn reset(root: &mut PathBuf, buffer: &mut String) {
    root.pop();
    buffer.clear();
}

impl Process {
    /// Creates a new [`Process`] given a `/proc/<PID>` path. This may fail if
    /// the process no longer exists or there are permissions issues.
    ///
    /// Note that this pre-allocates fields on **creation**! As such, some data
    /// might end up "outdated" depending on when you call some of the
    /// methods. Therefore, this struct is only useful for either fields
    /// that are unlikely to change, or are short-lived and
    /// will be discarded quickly.
    ///
    /// This takes in a buffer to avoid allocs; this function will clear the
    /// buffer.
    #[inline]
    pub(crate) fn from_path(
        pid_path: PathBuf, buffer: &mut String, get_threads: bool,
    ) -> anyhow::Result<(Process, Vec<PathBuf>)> {
        buffer.clear();

        let pid_dir = rustix::fs::openat(
            rustix::fs::CWD,
            pid_path.as_path(),
            OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;

        let pid = pid_path
            .as_path()
            .components()
            .next_back()
            .and_then(|s| s.to_string_lossy().parse::<Pid>().ok())
            .or_else(|| {
                rustix::fs::readlinkat(rustix::fs::CWD, pid_path.as_path(), vec![])
                    .ok()
                    .and_then(|s| s.to_string_lossy().parse::<Pid>().ok())
            })
            .ok_or_else(|| anyhow!("PID for {pid_path:?} was not found"))?;

        let uid = {
            let metadata = rustix::fs::fstat(&pid_dir);
            match metadata {
                Ok(md) => Some(md.st_uid),
                Err(_) => None,
            }
        };

        let mut root = pid_path;

        // NB: Whenever you add a new stat, make sure to pop the root and clear the
        // buffer!

        // Stat is pretty long, do this first to pre-allocate up-front.
        let stat =
            open_at(&mut root, "stat", &pid_dir).and_then(|file| Stat::from_file(file, buffer))?;
        reset(&mut root, buffer);

        let cmdline = if cmdline(&mut root, &pid_dir, buffer).is_ok() {
            // The clone will give a string with the capacity of the length of buffer, don't
            // worry.
            Some(buffer.clone())
        } else {
            None
        };
        reset(&mut root, buffer);

        let io = open_at(&mut root, "io", &pid_dir)
            .and_then(|file| Io::from_file(file, buffer))
            .ok();

        reset(&mut root, buffer);

        let threads = threads(&mut root, pid, get_threads);

        Ok((
            Process {
                pid,
                uid,
                stat,
                io,
                cmdline,
            },
            threads,
        ))
    }
}

#[inline]
fn cmdline(root: &mut PathBuf, fd: &OwnedFd, buffer: &mut String) -> anyhow::Result<()> {
    let _ = open_at(root, "cmdline", fd).map(|mut file| file.read_to_string(buffer))?;

    Ok(())
}

/// Opens a path. Note that this function takes in a mutable root - this will
/// mutate it to avoid allocations. You probably will want to pop the most
/// recent child after if you need to use the buffer again.
#[inline]
fn open_at(root: &mut PathBuf, child: &str, fd: &OwnedFd) -> anyhow::Result<File> {
    root.push(child);
    let new_fd = rustix::fs::openat(fd, &*root, OFlags::RDONLY | OFlags::CLOEXEC, Mode::empty())?;

    Ok(File::from(new_fd))
}

#[inline]
fn threads(root: &mut PathBuf, pid: Pid, get_threads: bool) -> Vec<PathBuf> {
    if get_threads {
        root.push("task");

        let Ok(task_dir) = rustix::fs::openat(
            rustix::fs::CWD,
            root.as_path(),
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        ) else {
            return Vec::new();
        };

        if let Ok(task) = rustix::fs::Dir::read_from(task_dir) {
            let pid_str = pid.to_string();

            return task
                .flatten()
                .filter_map(|thread_dir| {
                    let file_name = thread_dir.file_name();
                    let file_name = file_name.to_string_lossy();
                    let file_name = file_name.trim();

                    if is_str_numeric(file_name) && file_name != pid_str {
                        Some(root.join(file_name).to_path_buf())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
        }
    }

    Vec::new()
}

//! Process data collection for macOS.  Uses sysinfo and custom bindings.

pub mod sysctl_bindings;

use std::{io, process::Command};

use itertools::Itertools;

use super::UnixProcessExt;
use crate::{collection::Pid, utils::int_hash::IntHashMap};

pub(crate) struct MacOSProcessExt;

impl UnixProcessExt for MacOSProcessExt {
    #[inline]
    fn has_backup_proc_cpu_fn() -> bool {
        true
    }

    fn backup_proc_cpu(pids: &[Pid]) -> io::Result<IntHashMap<Pid, f32>> {
        let output = Command::new("ps")
            .args(["-o", "pid=,pcpu=", "-p"])
            .arg(
                // Has to look like this since otherwise, it you hit a `unstable_name_collisions`
                // warning.
                Itertools::intersperse(pids.iter().map(i32::to_string), ",".to_string())
                    .collect::<String>(),
            )
            .output()?;
        let mut result = IntHashMap::default();
        String::from_utf8_lossy(&output.stdout)
            .split_whitespace()
            .chunks(2)
            .into_iter()
            .for_each(|chunk| {
                let chunk: Vec<&str> = chunk.collect();
                if chunk.len() != 2 {
                    panic!("Unexpected 'ps' output");
                }
                let pid = chunk[0].parse();
                let usage = chunk[1].parse();
                if let (Ok(pid), Ok(usage)) = (pid, usage) {
                    result.insert(pid, usage);
                }
            });
        Ok(result)
    }

    fn parent_pid(process_val: &sysinfo::Process) -> Option<Pid> {
        process_val
            .parent()
            .map(|p| p.as_u32() as _)
            .or_else(|| fallback_macos_ppid(process_val.pid().as_u32() as _))
    }
}

fn fallback_macos_ppid(pid: Pid) -> Option<Pid> {
    sysctl_bindings::kinfo_process(pid)
        .map(|kinfo| kinfo.kp_eproc.e_ppid)
        .ok()
}

//! Partial bindings from Apple's open source code for getting process
//! information. Some of this is based on [heim's binding implementation](https://github.com/heim-rs/heim/blob/master/heim-process/src/sys/macos/bindings/process.rs).

use std::mem;

use anyhow::{Result, bail};
use libc::{
    CTL_KERN, KERN_PROC, KERN_PROC_PID, MAXCOMLEN, boolean_t, c_char, c_long, c_short, c_uchar,
    c_ushort, c_void, dev_t, gid_t, itimerval, pid_t, rusage, sigset_t, timeval, uid_t, xucred,
};
use mach2::vm_types::user_addr_t;

use crate::collection::Pid;

#[repr(C)]
pub(crate) struct kinfo_proc {
    pub kp_proc: extern_proc,
    pub kp_eproc: eproc,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct p_st1 {
    /// Doubly-linked run/sleep queue.
    p_forw: user_addr_t,
    p_back: user_addr_t,
}

#[repr(C)]
pub union p_un {
    pub p_st1: p_st1,

    /// process start time
    pub p_starttime: timeval,
}

/// Exported fields for kern sysctl. See
/// [`proc.h`](https://opensource.apple.com/source/xnu/xnu-201/bsd/sys/proc.h)
#[repr(C)]
pub(crate) struct extern_proc {
    pub p_un: p_un,

    /// Address space.
    pub p_vmspace: *mut vmspace,

    /// Signal actions, state (PROC ONLY). Should point to
    /// a `sigacts` but we don't really seem to need this.
    pub p_sigacts: user_addr_t,

    /// P_* flags.
    pub p_flag: i32,

    /// S* process status.
    pub p_stat: c_char,

    /// Process identifier.
    pub p_pid: pid_t,

    /// Save parent pid during ptrace.
    pub p_oppid: pid_t,

    /// Sideways return value from fdopen.
    pub p_dupfd: i32,

    /// where user stack was allocated
    pub user_stack: caddr_t,

    /// Which thread is exiting?
    pub exit_thread: *mut c_void,

    /// allow to debug
    pub p_debugger: i32,

    /// indication to suspend
    pub sigwait: boolean_t,

    /// Time averaged value of p_cpticks.
    pub p_estcpu: u32,

    /// Ticks of cpu time.
    pub p_cpticks: i32,

    /// %cpu for this process during p_swtime
    pub p_pctcpu: fixpt_t,

    /// Sleep address.
    pub p_wchan: *mut c_void,

    /// Reason for sleep.
    pub p_wmesg: *mut c_char,

    /// Time swapped in or out.
    pub p_swtime: u32,

    /// Time since last blocked.
    pub p_slptime: u32,

    /// Alarm timer.
    pub p_realtimer: itimerval,

    /// Real time.
    pub p_rtime: timeval,

    /// Statclock hit in user mode.
    pub p_uticks: u64,

    /// Statclock hits in system mode.
    pub p_sticks: u64,

    /// Statclock hits processing intr.
    pub p_iticks: u64,

    /// Kernel trace points.
    pub p_traceflag: i32,

    /// Trace to vnode. Originally a pointer to a struct of vnode.
    pub p_tracep: *mut c_void,

    /// DEPRECATED.
    pub p_siglist: i32,

    /// Vnode of executable. Originally a pointer to a struct of vnode.
    pub p_textvp: *mut c_void,

    /// If non-zero, don't swap.
    pub p_holdcnt: i32,

    /// DEPRECATED.
    pub p_sigmask: sigset_t,

    /// Signals being ignored.
    pub p_sigignore: sigset_t,

    /// Signals being caught by user.
    pub p_sigcatch: sigset_t,

    /// Process priority.
    pub p_priority: c_uchar,

    /// User-priority based on p_cpu and p_nice.
    pub p_usrpri: c_uchar,

    /// Process "nice" value.
    pub p_nice: c_char,

    pub p_comm: [c_char; MAXCOMLEN + 1],

    /// Pointer to process group. Originally a pointer to a `pgrp`.
    pub p_pgrp: *mut c_void,

    /// Kernel virtual addr of u-area (PROC ONLY). Originally a pointer to a
    /// `user`.
    pub p_addr: *mut c_void,

    /// Exit status for wait; also stop signal.
    pub p_xstat: c_ushort,

    /// Accounting flags.
    pub p_acflag: c_ushort,

    /// Exit information. XXX
    pub p_ru: *mut rusage,
}

const WMESGLEN: usize = 7;
const COMAPT_MAXLOGNAME: usize = 12;

/// See `_caddr_t.h`.
#[expect(non_camel_case_types)]
type caddr_t = *const libc::c_char;

/// See `types.h`.
#[expect(non_camel_case_types)]
type segsz_t = i32;

/// See `types.h`.
#[expect(non_camel_case_types)]
type fixpt_t = u32;

/// See [`proc.h`](https://opensource.apple.com/source/xnu/xnu-201/bsd/sys/proc.h)
#[repr(C)]
pub(crate) struct pcred {
    pub pc_lock: [c_char; 72],
    pub pc_ucred: *mut xucred,
    pub p_ruid: uid_t,
    pub p_svuid: uid_t,
    pub p_rgid: gid_t,
    pub p_svgid: gid_t,
    pub p_refcnt: i32,
}

/// See `vm.h`.
#[repr(C)]
pub(crate) struct vmspace {
    pub dummy: i32,
    pub dummy2: caddr_t,
    pub dummy3: [i32; 5],
    pub dummy4: [caddr_t; 3],
}

/// See [`sysctl.h`](https://opensource.apple.com/source/xnu/xnu-344/bsd/sys/sysctl.h).
#[repr(C)]
pub(crate) struct eproc {
    /// Address of proc. We just cheat and use a c_void pointer since we aren't
    /// using this.
    pub e_paddr: *mut c_void,

    /// Session pointer.  We just cheat and use a c_void pointer since we aren't
    /// using this.
    pub e_sess: *mut c_void,

    /// Process credentials
    pub e_pcred: pcred,

    /// Current credentials
    pub e_ucred: xucred,

    /// Address space
    pub e_vm: vmspace,

    /// Parent process ID
    pub e_ppid: pid_t,

    /// Process group ID
    pub e_pgid: pid_t,

    /// Job control counter
    pub e_jobc: c_short,

    /// Controlling tty dev
    pub e_tdev: dev_t,

    /// tty process group id
    pub e_tpgid: pid_t,

    /// tty session pointer.  We just cheat and use a c_void pointer since we
    /// aren't using this.
    pub e_tsess: *mut c_void,

    /// wchan message
    pub e_wmesg: [c_char; WMESGLEN + 1],

    /// text size
    pub e_xsize: segsz_t,

    /// text rss
    pub e_xrssize: c_short,

    /// text references
    pub e_xccount: c_short,

    pub e_xswrss: c_short,

    pub e_flag: c_long,

    /// short setlogin() name
    pub e_login: [c_char; COMAPT_MAXLOGNAME],

    pub e_spare: [c_long; 4],
}

/// Obtains the [`kinfo_proc`] given a process PID.
///
/// Based on the implementation from [heim](https://github.com/heim-rs/heim/blob/master/heim-process/src/sys/macos/bindings/process.rs#L235).
pub(crate) fn kinfo_process(pid: Pid) -> Result<kinfo_proc> {
    let mut name: [i32; 4] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, pid];
    let mut size = mem::size_of::<kinfo_proc>();
    let mut info = mem::MaybeUninit::<kinfo_proc>::uninit();

    // SAFETY: libc binding, we assume all arguments are valid.
    let result = unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            4,
            info.as_mut_ptr() as *mut libc::c_void,
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };

    if result < 0 {
        bail!("failed to get process for pid {pid}");
    }

    // sysctl succeeds but size is zero, happens when process has gone away
    if size == 0 {
        bail!("failed to get process for pid {pid}");
    }

    // SAFETY: info is initialized if result succeeded and returned a non-negative
    // result. If sysctl failed, it returns -1 with errno set.
    //
    // Source: https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man3/sysctl.3.html
    unsafe { Ok(info.assume_init()) }
}

#[cfg(test)]
mod test {
    use std::mem;

    use super::*;

    /// A quick test to ensure that things are sized correctly.
    #[test]
    fn test_struct_sizes() {
        assert_eq!(mem::size_of::<p_st1>(), 16);
        assert_eq!(mem::align_of::<p_st1>(), 8);

        assert_eq!(mem::size_of::<pcred>(), 104);
        assert_eq!(mem::align_of::<pcred>(), 8);

        assert_eq!(mem::size_of::<vmspace>(), 64);
        assert_eq!(mem::align_of::<vmspace>(), 8);

        assert_eq!(mem::size_of::<extern_proc>(), 296);
        assert_eq!(mem::align_of::<extern_proc>(), 8);

        assert_eq!(mem::size_of::<eproc>(), 376);
        assert_eq!(mem::align_of::<eproc>(), 8);

        assert_eq!(mem::size_of::<kinfo_proc>(), 672);
        assert_eq!(mem::align_of::<kinfo_proc>(), 8);
    }
}

