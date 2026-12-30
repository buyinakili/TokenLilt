use super::{canvas::*, model::*, scene::*, theme::Palette};
use chrono::{Datelike, Local, NaiveDate};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use tokenlilt::report::{Row, Snapshot};

fn total(rows: &[&Row], a: &Settings) -> Totals {
    let mut v = Totals::default();
    for r in rows {
        v.add(r, a);
    }
    v
}
fn distinct<'a>(values: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    values
        .filter(|s| seen.insert(*s))
        .map(str::to_owned)
        .collect()
}
pub fn price_models(s: &Snapshot, a: &Settings) -> Vec<String> {
    distinct(
        s.rows
            .iter()
            .map(|r| r.4.as_str())
            .chain(a.prices.keys().map(String::as_str))
            .chain(DEFAULTS.iter().map(|r| r.0)),
    )
}

pub fn build(
    s: &Snapshot,
    a: &Settings,
    p: Palette,
    expanded: Option<usize>,
    prices: (&str, &[String; 3]),
    time: i64,
    failed: bool,
) -> Scene {
    let mut u = Scene::default();
    if failed {
        u.text([17, 59, 145, 28], "读取失败。", 12, p.ink, L, false);
        u.fill([162, 59, 95, 28], p.tint(9), 6);
        u.text([162, 59, 95, 28], "重新读取", 12, p.ink, C, true);
        u.click([162, 59, 95, 28], Action::Refresh);
        return u;
    }
    if s.loading && s.rows.is_empty() {
        u.text([17, 59, 300, 28], "正在读取本地会话…", 12, p.ink, L, false);
        return u;
    }
    if a.tab == 3 {
        settings(&mut u, s, a, p, prices);
        u.footer = "本机数据".into();
    } else {
        let (start, end) = a.span(time, s.rows.last().map_or(time, |r| r.0));
        let rows: Vec<_> = s
            .rows
            .iter()
            .filter(|r| r.0 >= start && r.0 <= end)
            .collect();
        if a.tab == 1 {
            let v = total(&rows, a);
            u.footer = format!("共 {} 次调用", number(v.n));
            let mut period = date(start).format("%-m月%-d日").to_string();
            if date(start).date_naive() != date(end).date_naive() {
                period += &format!(" – {}", date(end).format("%-m月%-d日"));
            }
            u.text([17, 59, 232, 25], period, 12, p.ink, L, true);
            u.period(254, 59, a, p);
            let mut y = 84;
            if a.range == 6 {
                u.dates(y + 6, a, p);
                y += 34;
            }
            if a.display != "tokens" {
                y = quota(&mut u, y, &limits(s, time), p);
            }
            y = ledger(&mut u, y, &v, a, p) + 12;
            u.rule(y, p);
            trend(&mut u, y + 12, &rows, a, p, (start, end));
            y += 182;
            u.rule(y, p);
            y = ranking(&mut u, y + 13, s, &rows, a, p);
            u.rule(y, p);
            monthly(&mut u, y + 13, s, a, p);
        } else {
            calls(&mut u, s, &rows, a, p, expanded);
        }
    }
    if s.failed != 0 {
        u.footer = format!("{} 份日志未读取", s.failed);
    } else if s.loading {
        u.footer = "正在补全历史数据…".into();
    }
    u
}

fn quota(u: &mut Scene, mut y: i32, lim: &[Limit], p: Palette) -> i32 {
    if lim.is_empty() {
        return y;
    }
    y += 10;
    if lim.len() == 1 {
        let l = &lim[0];
        u.fill([17, y, 466, 56], p.tint(5), 8);
        u.text(
            [29, y + 7, 260, 20],
            if l.weekly {
                "本周剩余"
            } else {
                "5 小时剩余"
            },
            12,
            p.ink,
            L,
            false,
        );
        u.text([343, y + 6, 128, 21], l.value(), 16, p.accent, R, true);
        u.text(
            [29, y + 28, 310, 20],
            format!("{} 重置", stamp(l.reset)),
            11,
            p.tint(67),
            L,
            false,
        );
        return y + 56;
    }
    u.fill([17, y, 466, 96], p.tint(5), 10);
    for (i, l) in lim.iter().enumerate() {
        let (x, align, col) = if i == 0 {
            (27, R, p.accent)
        } else {
            (302, L, p.ink)
        };
        u.text(
            [x, y + 15, 171, 21],
            if l.weekly {
                "本周剩余"
            } else {
                "5 小时剩余"
            },
            12,
            p.ink,
            align,
            false,
        );
        u.text([x, y + 35, 171, 26], l.value(), 21, col, align, true);
        u.text(
            [x, y + 61, 171, 19],
            format!("{} 重置", stamp(l.reset)),
            11,
            p.tint(67),
            align,
            false,
        );
        let sweep = (l.remaining * 1.8).min(178.);
        u.arc(
            [217, y + 15, 66, 66],
            if i == 0 { 91. } else { -89. },
            178.,
            p.tint(12),
            6.,
        );
        u.arc(
            [217, y + 15, 66, 66],
            if i == 0 { 91. } else { 89. - sweep },
            sweep,
            col,
            6.,
        );
    }
    y + 96
}
fn ledger(u: &mut Scene, y: i32, v: &Totals, a: &Settings, p: Palette) -> i32 {
    let sum = v.sum();
    let mut start = -90.;
    let dial = [45, y + 19, 116, 116];
    u.arc(dial, 0., 360., p.tint(12), 10.);
    for (i, (label, n, col)) in [
        ("新输入", v.input - v.cache, p.accent),
        ("缓存读取", v.cache, p.cache()),
        ("输出", v.output, p.tint(45)),
    ]
    .into_iter()
    .enumerate()
    {
        let sweep = 360. * n as f32 / sum.max(1) as f32;
        u.arc(dial, start, (sweep - 2.34).max(0.), col, 10.);
        start += sweep;
        let top = y + 24 + i as i32 * 36;
        u.fill([201, top + 13, 8, 8], col, 2);
        u.text([215, top, 88, 34], label, 12, p.ink, L, false);
        u.text([304, top, 113, 34], short(n), 14, p.ink, R, true);
        u.text(
            [419, top, 56, 34],
            percentage(n, sum),
            11,
            p.tint(67),
            R,
            false,
        );
        if i < 2 {
            for j in 0..45 {
                u.fill([202 + j * 6, top + 35, 3, 1], p.tint(12), 0);
            }
        }
    }
    u.text([39, y + 51, 128, 33], short(sum), 24, p.ink, C, true);
    u.text(
        [39, y + 83, 128, 18],
        "Token 总量",
        11,
        p.tint(67),
        C,
        false,
    );
    let mut fee = usd(v.cost(), 2);
    if a.fx > 0.
        && let Some(d) = v.cost()
    {
        fee += &format!(" · ¥{:.2}", a.fx * d);
    }
    let top = y + 149;
    u.fill([17, top, 466, 61], p.tint(5), 7);
    for (i, (label, text, x, w)) in [
        ("预估费用", fee, 30, 170),
        ("缓存命中", percentage(v.cache, v.input), 220, 132),
        ("调用次数", number(v.n), 373, 102),
    ]
    .into_iter()
    .enumerate()
    {
        if i > 0 {
            u.fill([x - 13, top + 10, 1, 41], p.tint(12), 0);
        }
        u.text([x, top + 9, w, 19], label, 11, p.tint(67), L, false);
        let size = if text.chars().count() > 17 { 13 } else { 16 };
        u.text([x, top + 26, w, 25], text, size, p.ink, L, true);
    }
    if v.unknown > 0 {
        u.text(
            [18, top + 64, 462, 18],
            format!("* {} 次缺少适用单价，金额已排除。", v.unknown),
            11,
            p.tint(67),
            L,
            false,
        );
        top + 84
    } else {
        top + 61
    }
}
fn trend(u: &mut Scene, y: i32, rows: &[&Row], a: &Settings, p: Palette, period: (i64, i64)) {
    let (mut start, end) = period;
    let width = end - start;
    let step = if width <= DAY {
        3600000
    } else if width <= 100 * DAY {
        DAY
    } else {
        (width as f64 / (65 * DAY) as f64).ceil() as i64 * DAY
    };
    start = if step < DAY {
        start / step * step
    } else {
        midnight(date(start).date_naive())
    };
    let count = (((end - start) / step + 1) as usize).clamp(1, 110);
    let mut bins = vec![Totals::default(); count];
    for r in rows {
        if let Some(v) = bins.get_mut(((r.0 - start) / step) as usize) {
            v.add(r, a);
        }
    }
    let peak = bins.iter().map(Totals::sum).max().unwrap_or(1).max(1);
    u.text([17, y, 59, 20], "调用时段", 13, p.ink, L, true);
    u.text([76, y, 80, 20], PERIOD[a.range], 11, p.tint(67), L, false);
    u.text(
        [173, y, 310, 20],
        format!(
            "{} · 悬停查看",
            if step < DAY {
                "每小时 Token".into()
            } else if step == DAY {
                "每日 Token".into()
            } else {
                format!("每 {} 天一组", step / DAY)
            }
        ),
        11,
        p.tint(67),
        R,
        false,
    );
    for i in 0..=4 {
        let line = y + 126 - i * 22;
        u.text(
            [14, line - 8, 41, 16],
            short((peak * i as u64 + 2) / 4),
            10,
            p.tint(67),
            R,
            false,
        );
        for j in 0..70 {
            u.fill([56 + j * 6, line, 3, 1], p.tint(12), 0);
        }
    }
    let ticks = if count <= 12 { count } else { 8 };
    for (i, v) in bins.iter().enumerate() {
        let x0 = 56 + (i * 418 / count) as i32;
        let x1 = 56 + ((i + 1) * 418 / count) as i32;
        let t = start + i as i64 * step;
        let bar = ((x1 - x0) * 72 / 100).clamp(2, 22);
        let h = (88. * v.sum() as f64 / peak as f64).round().max(2.) as i32;
        u.fill(
            [(x0 + x1 - bar) / 2, y + 126 - h, bar, h],
            if v.sum() == peak {
                p.accent
            } else if v.n == 0 {
                p.tint(12)
            } else {
                p.cache()
            },
            2,
        );
        if (0..ticks).any(|j| ((count - 1) * j * 2 + ticks - 1) / (2 * (ticks - 1).max(1)) == i) {
            u.text(
                [((x0 + x1) / 2 - 21).min(445), y + 130, 42, 18],
                date(t)
                    .format(if step < DAY { "%H:%M" } else { "%m-%d" })
                    .to_string(),
                10,
                p.tint(67),
                C,
                false,
            );
        }
        let mut when = date(t)
            .format(if step < DAY {
                "%m-%d %H:%M"
            } else {
                "%Y-%m-%d"
            })
            .to_string();
        if step > DAY {
            when += &format!(" 至 {}", date(t + step - DAY).date_naive());
        }
        u.hit(
            [x0, y + 26, x1 - x0, 125],
            Action::None,
            format!(
                "{}\n{} Token · {} 次\n缓存命中 {} · {}",
                when,
                number(v.sum()),
                v.n,
                percentage(v.cache, v.input),
                usd(v.cost(), 3)
            ),
            None,
        );
    }
}
fn ranking(u: &mut Scene, y: i32, s: &Snapshot, rows: &[&Row], a: &Settings, p: Palette) -> i32 {
    u.tabs(
        (17, y),
        &["模型排行", "会话排行"],
        &[54, 54],
        a.rank,
        Action::Rank,
        p,
    );
    u.tabs(
        (328, y),
        &["Token", "费用", "均速", "调用"],
        &[40, 36, 36, 36],
        a.metric,
        Action::Metric,
        p,
    );
    let mut groups: Vec<(String, usize, Totals)> = vec![];
    let mut keys = HashMap::new();
    for r in rows {
        let key = if a.rank == 0 {
            r.4.as_str()
        } else {
            s.sessions[r.1].4.as_str()
        };
        let idx = *keys.entry(key).or_insert_with(|| {
            groups.push((r.4.clone(), r.1, Totals::default()));
            groups.len() - 1
        });
        groups[idx].2.add(r, a);
    }
    groups.sort_by(|l, r| r.2.metric(a.metric).total_cmp(&l.2.metric(a.metric)));
    let peak = groups
        .first()
        .map_or(1., |x| x.2.metric(a.metric))
        .max(1e-12);
    if groups.is_empty() {
        u.text(
            [17, y + 35, 466, 48],
            "这个周期内没有调用记录",
            12,
            p.tint(67),
            C,
            false,
        );
        return y + 100;
    }
    for (j, (m, id, v)) in groups.iter().take(6).enumerate() {
        let top = y + 32 + 28 * j as i32;
        let name = if a.rank == 0 {
            model(m)
        } else {
            title(s, *id).into()
        };
        let heading = if a.rank == 0 {
            name.clone()
        } else {
            format!("{}\n{}", name, project(s, *id))
        };
        let label = match a.metric {
            1 => usd(v.cost(), 2),
            2 => {
                if v.ms > 0 {
                    format!("≈ {} t/s", v.speed_text())
                } else {
                    "—".into()
                }
            }
            3 => format!("{} 次", number(v.n)),
            _ => short(v.sum()),
        };
        let w = label_width(&name, 12).clamp(65, 229);
        u.text(
            [17, top, 24, 28],
            format!("{:02}", j + 1),
            11,
            p.tint(67),
            L,
            false,
        );
        u.text([42, top, w, 28], name, 12, p.ink, L, false);
        u.fill([53 + w, top + 11, 346 - w, 6], p.tint(12), 3);
        u.fill(
            [
                53 + w,
                top + 11,
                ((346 - w) as f64 * v.metric(a.metric) / peak).round() as i32,
                6,
            ],
            p.color(j),
            3,
        );
        u.text([402, top, 81, 28], label, 12, p.ink, R, true);
        u.hit(
            [17, top, 466, 28],
            Action::None,
            format!(
                "{}\n{} 次 · {} Token\n缓存命中 {} · {}",
                heading,
                number(v.n),
                number(v.sum()),
                percentage(v.cache, v.input),
                usd(v.cost(), 3)
            ),
            None,
        );
    }
    y + 44 + 28 * groups.len().min(6) as i32
}
fn label_width(s: &str, sz: i32) -> i32 {
    s.chars()
        .map(|c| if c.is_ascii() { (sz + 2) / 2 } else { sz })
        .sum::<i32>()
        + 6
}
fn monthly(u: &mut Scene, y: i32, s: &Snapshot, a: &Settings, p: Palette) {
    let mut years = BTreeSet::from([Local::now().year(), a.year]);
    let mut months: [BTreeMap<&str, Totals>; 12] = Default::default();
    let mut sums: [Totals; 12] = Default::default();
    let mut models = BTreeSet::new();
    let mut bounds: (i64, i64) = (0, 0);
    let mut index = 0;
    let mut year = 0;
    for r in &s.rows {
        if r.0 < bounds.0 || r.0 >= bounds.1 {
            let d = date(r.0);
            year = d.year();
            index = d.month0() as usize;
            years.insert(year);
            let first = NaiveDate::from_ymd_opt(year, d.month(), 1).unwrap();
            bounds = (midnight(first), midnight(first + chrono::Months::new(1)));
        }
        models.insert(r.4.as_str());
        if year == a.year {
            sums[index].add(r, a);
            months[index].entry(&r.4).or_default().add(r, a);
        }
    }
    let colors: BTreeMap<_, _> = models
        .into_iter()
        .enumerate()
        .map(|(i, m)| (m, p.color(i)))
        .collect();
    u.text([17, y, 59, 30], "月度统计", 13, p.ink, L, true);
    u.select(
        [78, y, 75, 30],
        List::Year,
        years
            .iter()
            .rev()
            .map(|v| (v.to_string(), v.to_string()))
            .collect(),
        &a.year.to_string(),
        p,
    );
    u.text(
        [211, y, 272, 30],
        "全年 · 悬停查看模型",
        11,
        p.tint(67),
        R,
        false,
    );
    let peak = sums.iter().map(Totals::sum).max().unwrap_or(1).max(1);
    let today = Local::now();
    for (i, v) in sums.iter().enumerate() {
        let x = 17 + (i * 466 / 12) as i32;
        let mut top = y + 129;
        let mut tip = format!("{} 年 {} 月 · {}", a.year, i + 1, usd(v.cost(), 2));
        let mut data: Vec<_> = months[i].iter().collect();
        data.sort_by_key(|(_, v)| std::cmp::Reverse(v.sum()));
        for (m, g) in data {
            let h = (g.sum() as f64 * 74. / peak as f64).round() as i32;
            top -= h;
            u.fill([x + 9, top, 20, h], colors[m], 0);
            tip += &format!("\n{}  {} · {}", model(m), short(g.sum()), usd(g.cost(), 2));
        }
        if v.n > 0 {
            u.text(
                [x - 3, top - 18, 45, 17],
                usd(v.cost(), 2),
                10,
                p.tint(67),
                C,
                false,
            );
            u.text(
                [x - 3, y + 149, 45, 17],
                short(v.sum()),
                10,
                p.tint(67),
                C,
                false,
            );
        } else {
            u.fill([x + 17, top - 2, 4, 4], p.tint(67), 2);
        }
        let active = a.year == today.year() && i == today.month0() as usize;
        u.text(
            [x, y + 131, 39, 18],
            format!("{}月", i + 1),
            10,
            if active { p.accent } else { p.tint(67) },
            C,
            false,
        );
        u.hit([x, y + 35, 39, 134], Action::None, tip, None);
    }
    let (mut x, mut bottom) = (17, y + 177);
    for (m, col) in colors {
        if !months.iter().any(|month| month.contains_key(m)) {
            continue;
        }
        let name = model(m);
        let w = (label_width(&name, 11) + 27).min(466);
        if x + w > 488 {
            x = 17;
            bottom += 22;
        }
        u.fill([x, bottom + 6, 6, 6], col, 3);
        u.text([x + 12, bottom, w - 16, 18], name, 11, p.tint(67), L, false);
        x += w;
    }
    u.finish(bottom + 33);
}

struct Group<'a> {
    r: &'a Row,
    v: Totals,
    models: Vec<&'a str>,
}
fn group<'a>(actual: &[&'a Row], a: &Settings) -> Vec<Group<'a>> {
    let mut groups: Vec<Group> = vec![];
    let mut keys = HashMap::new();
    for (i, &r) in actual.iter().enumerate() {
        let k = match a.mode {
            0 => (r.2, ""),
            1 => (i, ""),
            _ => (0, r.4.as_str()),
        };
        let idx = *keys.entry(k).or_insert_with(|| {
            groups.push(Group {
                r,
                v: Totals::default(),
                models: vec![],
            });
            groups.len() - 1
        });
        let g = &mut groups[idx];
        g.v.add(r, a);
        if !g.models.contains(&r.4.as_str()) {
            g.models.push(&r.4);
        }
    }
    groups
}
fn calls(
    u: &mut Scene,
    s: &Snapshot,
    rows: &[&Row],
    a: &Settings,
    p: Palette,
    expanded: Option<usize>,
) {
    let sid = s.sessions.iter().position(|x| x.4 == a.session_key);
    let actual: Vec<_> = rows
        .iter()
        .copied()
        .filter(|r| (a.filter.is_empty() || r.4 == a.filter) && sid.is_none_or(|id| id == r.1))
        .collect();
    let sum = total(&actual, a);
    let count = number(sum.n);
    u.footer = format!("已选 {count} 次 · {}", usd(sum.cost(), 3));
    let title_step = format!("按步查看 ({count})");
    let tw = label_width(&title_step, 11).max(83);
    u.tabs(
        (13, 60),
        &["按轮", &title_step, "总汇总"],
        &[32, tw, 43],
        a.mode,
        Action::Mode,
        p,
    );
    let mut models = vec![(String::new(), "全部模型".into())];
    models.extend(
        distinct(s.rows.iter().map(|r| r.4.as_str()))
            .into_iter()
            .map(|m| {
                let text = model(&m);
                (m, text)
            }),
    );
    u.select([362, 59, 125, 27], List::Model, models, &a.filter, p);
    u.period(13, 93, a, p);
    let mut sessions = vec![(String::new(), "全部会话".into())];
    let mut latest = HashMap::new();
    for r in &s.rows {
        if let std::collections::hash_map::Entry::Vacant(slot) = latest.entry(r.1) {
            slot.insert(r.0);
            let label = &s.sessions[r.1];
            let mut text = project(s, r.1);
            if !label.3.is_empty() {
                text = format!("{} · {text}", label.3);
            }
            sessions.push((label.4.clone(), text));
        }
    }
    u.select(
        [352, 92, 135, 27],
        List::Session,
        sessions,
        &a.session_key,
        p,
    );
    let mut y = 127;
    if a.range == 6 {
        u.dates(y, a, p);
        y += 33;
    }
    if let Some(r) = s.rows.iter().find(|r| sid.is_none_or(|i| i == r.1)) {
        let t = if s.sessions[r.1].3.is_empty() {
            project(s, r.1)
        } else {
            title(s, r.1).to_owned()
        };
        let rate = if r.15 {
            percentage(r.6, r.5)
        } else {
            "—".into()
        };
        let info = if r.15 {
            format!("缓存读取 {} / {} Token", number(r.6), number(r.5))
        } else {
            "未报告缓存用量".into()
        };
        let desc = format!(
            "{}\n{} · {}\n{}\n最近一次记录，下一次是否命中以实际返回为准",
            t.replace(['\r', '\n'], " "),
            date(r.0).format("%Y-%m-%d %H:%M:%S"),
            model(&r.4).replace(['\r', '\n'], " "),
            info
        );
        let w = label_width(&last(r.0, now()), 11).clamp(84, 167);
        u.fill([13, y, 474, 31], p.tint(5), 6);
        u.age([21, y, w, 31], r.0, p.tint(67));
        u.text(
            [27 + w, y, 337 - w, 31],
            format!("{t} · {}", model(&r.4)),
            11,
            p.tint(67),
            L,
            false,
        );
        u.text(
            [364, y, 115, 31],
            format!("上次命中率 {rate}"),
            11,
            p.ink,
            R,
            true,
        );
        u.hit([13, y, 474, 31], Action::None, desc, None);
        y += 39;
    }
    if a.mode == 2 {
        y = ledger(u, y, &sum, a, p) + 4;
    }
    let left = [13, 56, 174, 222, 265, 379, 431, 487];
    let head = [
        ["轮次", "步序", "调用"][a.mode],
        "模型",
        "≈ 速度",
        if a.mode == 1 { "≈ 首字" } else { "首字" },
        "输入 / 推理 / 其他",
        "缓存",
        "费用",
    ];
    for j in 0..7 {
        let b = [left[j] + 2, y, left[j + 1] - left[j] - 4, 25];
        u.text(b, head[j], 11, p.tint(67), if j < 2 { L } else { R }, false);
        if j == 2 || j == 3 {
            u.hit(
                b,
                Action::None,
                if j == 2 {
                    "输出 Token ÷ 首个流事件至响应结束的时间。仅统计有匹配时间的调用。"
                } else {
                    "按步为请求至首个流事件的估计时间。按轮优先采用 Codex 记录的首字耗时。"
                },
                None,
            );
        }
    }
    y += 25;
    u.rule(y, p);
    // The step view has one row per call. Aggregate only the visible page,
    // even when the user has selected the full history.
    let (grouped, total_groups) = if a.mode == 1 {
        let n = actual.len();
        let start = PAGE * a.page.min(n.saturating_sub(1) / PAGE);
        (group(&actual[start..(start + PAGE).min(n)], a), n)
    } else {
        let all = group(&actual, a);
        let n = all.len();
        let start = PAGE * a.page.min(n.saturating_sub(1) / PAGE);
        (all.into_iter().skip(start).take(PAGE).collect(), n)
    };
    u.max_page = total_groups.saturating_sub(1) / PAGE;
    let page = a.page.min(u.max_page);
    for (offset, g) in grouped.iter().enumerate() {
        let pos = page * PAGE + offset;
        let r = g.r;
        let v = &g.v;
        let id = if a.mode == 2 { sid } else { Some(r.1) };
        let mut name = g
            .models
            .iter()
            .map(|m| model(m))
            .collect::<Vec<_>>()
            .join(" / ");
        if a.mode == 1 && !r.12.is_empty() {
            name += &format!(" · {}", r.12);
        }
        let speed = v.speed_text();
        let tt = match a.mode {
            0 => v.first,
            1 => r.9,
            _ => 0,
        };
        let step = if a.mode == 0 { r.2 + 1 } else { r.3 };
        let label = if a.mode == 2 {
            number(v.n)
        } else {
            format!("#{step}")
        };
        let detail = match a.mode {
            0 => format!("第 {step} 轮 · {} 次", v.n),
            1 => format!("会话内第 {step} 步"),
            _ => format!("共 {} 次", v.n),
        };
        let ratio = if v.input == 0 {
            1.
        } else {
            v.cache as f64 / v.input as f64
        };
        let b = [13, y + 1, 474, 27];
        let selected = expanded == Some(pos);
        if selected {
            u.fill(b, p.tint(9), 0);
        } else if ratio < 0.25 {
            u.fill(b, mix(p.red(), p.bg, 7), 0);
            u.fill([13, y + 1, 2, 27], p.red(), 0);
        }
        let cols = [
            label,
            name.clone(),
            speed.clone(),
            if tt > 0 {
                format!("{:.1}s", tt as f64 / 1000.)
            } else {
                "—".into()
            },
            format!(
                "{} / {} / {}",
                short(v.input),
                short(v.reasoning),
                short(v.output.saturating_sub(v.reasoning))
            ),
            percentage(v.cache, v.input),
            usd(v.cost(), 3),
        ];
        for j in 0..7 {
            let col = match j {
                0 | 6 if ratio < 0.25 => p.red(),
                3 if tt > 5000 => p.orange(),
                5 if ratio >= 0.9 => p.green(),
                5 if ratio < 0.5 => p.red(),
                5 => p.orange(),
                _ => p.ink,
            };
            let size = if j == 4 && cols[j].chars().count() > 18 {
                10
            } else {
                11
            };
            u.text(
                [left[j] + 2, y, left[j + 1] - left[j] - 4, 28],
                &cols[j],
                size,
                col,
                if j < 2 { L } else { R },
                j == 1 || j >= 5,
            );
        }
        let mut tip = if let Some(i) = id {
            format!("{}\n", title(s, i).replace(['\r', '\n'], " "))
        } else {
            String::new()
        };
        tip += &format!(
            "{}  {detail}\n{}\n输入 {}（缓存 {}） · 输出 {}\n",
            stamp(v.t),
            name.replace(['\r', '\n'], " "),
            number(v.input),
            number(v.cache),
            number(v.output)
        );
        if v.ms > 0 {
            tip += &format!("估算速度 {speed} tok/s · ");
        }
        tip += &format!("估算费用 {}", usd(v.cost(), 5));
        u.hit(
            b,
            Action::Detail(pos),
            tip,
            id.and_then(|i| latest.get(&i).copied()),
        );
        y += 28;
        u.rule(y, p);
        if selected {
            let project = if a.mode == 2 {
                String::new()
            } else {
                format!("{} · ", project(s, r.1))
            };
            let mut text = format!(
                "{} · {detail} · {project}{name}\n输入 {}　新输入 {}　命中 {}　输出 {}（推理 {}）\n",
                stamp(v.t),
                number(v.input),
                number(v.input - v.cache),
                number(v.cache),
                number(v.output),
                number(v.reasoning)
            );
            if a.mode == 1
                && let Some([i, c, o]) = a.parts(r)
            {
                text += &format!(
                    "新输入 {} ＋ 缓存 {} ＋ 输出 {}　",
                    usd(Some(i), 5),
                    usd(Some(c), 5),
                    usd(Some(o), 5)
                );
            }
            text += &format!("预估 {}", usd(v.cost(), 5));
            if a.mode == 1 && r.14 != 0 {
                text += " · 旧版日志用量事件";
            }
            if v.unknown != 0 {
                text += " · 无单价部分未计费";
            }
            let before = y;
            y = u.paragraph(21, y + 8, 457, &text, 11, p.ink) + 8;
            u.fill([13, before, 474, y - before], p.tint(9), 0);
            u.rule(y, p);
        }
    }
    if grouped.is_empty() {
        u.text(
            [13, y, 474, 69],
            "此范围暂无匹配记录",
            12,
            p.tint(67),
            C,
            false,
        );
        y += 69;
    }
    y += 7;
    u.text(
        [13, y, 212, 25],
        "速度单位 tok/s · 点击行展开 · — 无数据",
        10,
        p.tint(67),
        L,
        false,
    );
    for (x, w, name, next) in [
        (244, 43, "最新", 0),
        (291, 49, "上一页", page.saturating_sub(1)),
        (436, 51, "下一页", (page + 1).min(u.max_page)),
    ] {
        let b = [x, y, w, 25];
        u.text(
            b,
            name,
            11,
            if next == page { p.tint(35) } else { p.ink },
            C,
            false,
        );
        if page != next {
            u.click(b, Action::Page(next));
        }
    }
    u.text(
        [341, y, 95, 25],
        format!("{} / {}", page + 1, u.max_page + 1),
        11,
        p.ink,
        C,
        false,
    );
    u.finish(y + 39);
}
fn settings(
    u: &mut Scene,
    s: &Snapshot,
    a: &Settings,
    p: Palette,
    (price_model, draft): (&str, &[String; 3]),
) {
    let mute = p.tint(67);
    u.text([17, 59, 430, 22], "计价与胶囊", 13, p.ink, L, true);
    u.text([17, 89, 180, 30], "胶囊显示", 12, mute, L, false);
    u.select(
        [347, 89, 136, 30],
        List::Display,
        DISPLAY
            .iter()
            .map(|(v, l)| (v.to_string(), l.to_string()))
            .collect(),
        &a.display,
        p,
    );
    u.fill([17, 129, 466, 1], p.tint(12), 0);
    u.text([17, 140, 188, 30], "费用倍率", 12, mute, L, false);
    edit(
        u,
        [393, 140, 90, 30],
        &a.multiplier.to_string(),
        Field::Factor,
        p,
    );
    u.fill([17, 180, 466, 1], p.tint(12), 0);
    u.paragraph(17,190,466,"每百万 Token 美元单价 · 新输入 / 缓存读取 / 输出。自定义单价按固定价格估算，适用于全部历史记录。",12,mute);
    let options = price_models(s, a)
        .into_iter()
        .map(|m| (m.clone(), m))
        .collect();
    u.select([17, 235, 167, 30], List::Price, options, price_model, p);
    for (i, d) in draft.iter().enumerate() {
        let b = [17 + i as i32 * 118, 273, 112, 30];
        edit(u, b, d, Field::Price(i), p);
        if d.is_empty() {
            u.text(
                [b[0] + 7, b[1], 92, 30],
                ["新输入", "缓存", "输出"][i],
                12,
                mute,
                L,
                false,
            );
        }
    }
    for (x, name, action) in [(373, "保存", Action::Save), (430, "还原", Action::Reset)] {
        let b = [x, 273, 53, 30];
        u.text(b, name, 12, p.ink, C, false);
        u.click(b, action);
    }
    u.rule(315, p);
    u.text([17, 328, 440, 20], "显示与数据", 13, p.ink, L, true);
    let updated = s
        .quota
        .as_ref()
        .map_or_else(|| "等待用量记录".into(), |q| stamp(q.time));
    for (i, (name, value)) in [
        ("额度更新时间", updated),
        ("日志范围", "本机活动及归档会话 · 约 3 秒检查一次".into()),
        ("日志读取异常", format!("{} 个文件", s.failed)),
    ]
    .into_iter()
    .enumerate()
    {
        let top = 348 + 39 * i as i32;
        u.text([17, top, 150, 39], name, 12, mute, L, false);
        u.text([151, top, 332, 39], value, 12, p.ink, R, true);
        u.fill([17, top + 38, 466, 1], p.tint(12), 0);
    }
    u.text(
        [17, 475, 340, 30],
        "人民币参考汇率（每美元）",
        12,
        mute,
        L,
        false,
    );
    edit(
        u,
        [393, 475, 90, 30],
        &if a.fx > 0. {
            a.fx.to_string()
        } else {
            String::new()
        },
        Field::Rate,
        p,
    );
    if a.fx == 0. {
        u.text([401, 475, 75, 30], "不折算", 12, mute, L, false);
    }
    u.rule(528, p);
    u.text([17, 541, 433, 20], "统计口径", 13, p.ink, L, true);
    let mut y = 570;
    for line in [
        "额度来自本机 Codex 日志。同套餐的周额度记录在 15 分钟内交错时，优先采用重置时间较晚的周期。切换账号后请核对更新时间和重置时间。拖动圆环可移动，点击外部、再次点击圆环或按 Esc 收起。",
        "步序按会话独立计数。缓存命中率按缓存输入占全部输入的比例计算。输出已含推理，其他输出包含正文和工具调用。",
        "逐步首字与速度根据本机请求、首个流事件及响应结束时间估算。缺少匹配时显示 —。按轮首字使用已完成轮次的记录，均速仅计可匹配的输出和时长。",
        "按内置参考价或自定义单价与倍率折算美元，未含工具、加速等费用，不代表订阅扣款。内置价格输入超过 272k 时按长上下文估算。无适用价格时显示 —。",
    ] {
        y = u.paragraph(17, y, 466, line, 12, mute) + 16;
    }
    u.rule(y, p);
    y += 12;
    u.text([17, y, 400, 20], "本机隐私", 13, p.ink, L, true);
    y = u.paragraph(
        17,
        y + 29,
        466,
        "仅读取本机用量和计时记录，不上传数据。统计限于本机可见的会话。项目名用于区分会话。",
        12,
        mute,
    ) + 12;
    u.fill([17, y, 76, 30], p.tint(9), 6);
    u.text([17, y, 76, 30], "重新读取", 12, p.ink, C, false);
    u.click([17, y, 76, 30], Action::Refresh);
    u.text([397, y, 86, 30], "退出悬浮窗", 12, p.red(), C, false);
    u.click([397, y, 86, 30], Action::Exit);
    u.finish(y + 42);
}
fn edit(u: &mut Scene, b: Box4, value: &str, field: Field, p: Palette) {
    u.boxed(b, p);
    u.text(
        [b[0] + 8, b[1], b[2] - 16, b[3]],
        value,
        12,
        p.ink,
        L,
        false,
    );
    u.click(b, Action::Edit(field));
}
