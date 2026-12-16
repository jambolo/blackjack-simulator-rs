//! Embeds the strategy charts and selects one by rules.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use serde::Deserialize;

use crate::strategy_loader::{
    BasicStrategyData, OptimizedBasicStrategy, StrategyAction, StrategyRows,
};
use crate::types::{BlackjackRules, DECK_COUNTS, DEFAULT_RULES, PEEK_STYLES, PeekStyle};

pub type FileRows = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct StrategyMeta {
    pub decks: Vec<u32>,
    pub peek_style: String,
    pub dealer_stands_on_soft_17: bool,
    pub double_after_split_allowed: bool,
    pub surrender_allowed: bool,
    #[serde(default)]
    pub surrender_type: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct StrategyActions {
    #[serde(default)]
    pub hard: FileRows,
    #[serde(default)]
    pub soft: FileRows,
    #[serde(default)]
    pub pair: FileRows,
}

/// Strategy file format of the JSON charts.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct StrategyFile {
    pub meta: StrategyMeta,
    #[serde(default)]
    pub dealer_upcards: Vec<String>,
    pub actions: StrategyActions,
    #[serde(default)]
    pub legend: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct StrategyChart {
    pub file: &'static str,
    pub meta: StrategyMeta,
    pub data: BasicStrategyData,
    pub strategy: Arc<OptimizedBasicStrategy>,
}

const UPCARDS: [&str; 10] = ["2", "3", "4", "5", "6", "7", "8", "9", "10", "A"];
const HARD_CODES: [&str; 6] = ["H", "S", "Dh", "Ds", "Rh", "Rs"];
const PAIR_CODES: [&str; 8] = ["H", "S", "P", "Dh", "Ds", "Rh", "Rs", "Rp"];

/// Embedded chart sources: (file name without extension, JSON text).
pub const STRATEGY_SOURCES: [(&str, &str); 48] = [
    (
        "1D_H17_DAS_LS-american",
        include_str!("../strategies/1D_H17_DAS_LS-american.json"),
    ),
    (
        "1D_H17_DAS_NS-american",
        include_str!("../strategies/1D_H17_DAS_NS-american.json"),
    ),
    (
        "1D_H17_NDAS_LS-american",
        include_str!("../strategies/1D_H17_NDAS_LS-american.json"),
    ),
    (
        "1D_H17_NDAS_NS-american",
        include_str!("../strategies/1D_H17_NDAS_NS-american.json"),
    ),
    (
        "1D_S17_DAS_LS-american",
        include_str!("../strategies/1D_S17_DAS_LS-american.json"),
    ),
    (
        "1D_S17_DAS_NS-american",
        include_str!("../strategies/1D_S17_DAS_NS-american.json"),
    ),
    (
        "1D_S17_NDAS_LS-american",
        include_str!("../strategies/1D_S17_NDAS_LS-american.json"),
    ),
    (
        "1D_S17_NDAS_NS-american",
        include_str!("../strategies/1D_S17_NDAS_NS-american.json"),
    ),
    (
        "2D_H17_DAS_LS-american",
        include_str!("../strategies/2D_H17_DAS_LS-american.json"),
    ),
    (
        "2D_H17_DAS_NS-american",
        include_str!("../strategies/2D_H17_DAS_NS-american.json"),
    ),
    (
        "2D_H17_NDAS_LS-american",
        include_str!("../strategies/2D_H17_NDAS_LS-american.json"),
    ),
    (
        "2D_H17_NDAS_NS-american",
        include_str!("../strategies/2D_H17_NDAS_NS-american.json"),
    ),
    (
        "2D_S17_DAS_LS-american",
        include_str!("../strategies/2D_S17_DAS_LS-american.json"),
    ),
    (
        "2D_S17_DAS_NS-american",
        include_str!("../strategies/2D_S17_DAS_NS-american.json"),
    ),
    (
        "2D_S17_NDAS_LS-american",
        include_str!("../strategies/2D_S17_NDAS_LS-american.json"),
    ),
    (
        "2D_S17_NDAS_NS-american",
        include_str!("../strategies/2D_S17_NDAS_NS-american.json"),
    ),
    (
        "6D_H17_DAS_LS-american",
        include_str!("../strategies/6D_H17_DAS_LS-american.json"),
    ),
    (
        "6D_H17_DAS_NS-american",
        include_str!("../strategies/6D_H17_DAS_NS-american.json"),
    ),
    (
        "6D_H17_NDAS_LS-american",
        include_str!("../strategies/6D_H17_NDAS_LS-american.json"),
    ),
    (
        "6D_H17_NDAS_NS-american",
        include_str!("../strategies/6D_H17_NDAS_NS-american.json"),
    ),
    (
        "6D_S17_DAS_LS-american",
        include_str!("../strategies/6D_S17_DAS_LS-american.json"),
    ),
    (
        "6D_S17_DAS_NS-american",
        include_str!("../strategies/6D_S17_DAS_NS-american.json"),
    ),
    (
        "6D_S17_NDAS_LS-american",
        include_str!("../strategies/6D_S17_NDAS_LS-american.json"),
    ),
    (
        "6D_S17_NDAS_NS-american",
        include_str!("../strategies/6D_S17_NDAS_NS-american.json"),
    ),
    (
        "1D_H17_DAS_LS_ENHC",
        include_str!("../strategies/1D_H17_DAS_LS_ENHC.json"),
    ),
    (
        "1D_H17_DAS_NS_ENHC",
        include_str!("../strategies/1D_H17_DAS_NS_ENHC.json"),
    ),
    (
        "1D_H17_NDAS_LS_ENHC",
        include_str!("../strategies/1D_H17_NDAS_LS_ENHC.json"),
    ),
    (
        "1D_H17_NDAS_NS_ENHC",
        include_str!("../strategies/1D_H17_NDAS_NS_ENHC.json"),
    ),
    (
        "1D_S17_DAS_LS_ENHC",
        include_str!("../strategies/1D_S17_DAS_LS_ENHC.json"),
    ),
    (
        "1D_S17_DAS_NS_ENHC",
        include_str!("../strategies/1D_S17_DAS_NS_ENHC.json"),
    ),
    (
        "1D_S17_NDAS_LS_ENHC",
        include_str!("../strategies/1D_S17_NDAS_LS_ENHC.json"),
    ),
    (
        "1D_S17_NDAS_NS_ENHC",
        include_str!("../strategies/1D_S17_NDAS_NS_ENHC.json"),
    ),
    (
        "2D_H17_DAS_LS_ENHC",
        include_str!("../strategies/2D_H17_DAS_LS_ENHC.json"),
    ),
    (
        "2D_H17_DAS_NS_ENHC",
        include_str!("../strategies/2D_H17_DAS_NS_ENHC.json"),
    ),
    (
        "2D_H17_NDAS_LS_ENHC",
        include_str!("../strategies/2D_H17_NDAS_LS_ENHC.json"),
    ),
    (
        "2D_H17_NDAS_NS_ENHC",
        include_str!("../strategies/2D_H17_NDAS_NS_ENHC.json"),
    ),
    (
        "2D_S17_DAS_LS_ENHC",
        include_str!("../strategies/2D_S17_DAS_LS_ENHC.json"),
    ),
    (
        "2D_S17_DAS_NS_ENHC",
        include_str!("../strategies/2D_S17_DAS_NS_ENHC.json"),
    ),
    (
        "2D_S17_NDAS_LS_ENHC",
        include_str!("../strategies/2D_S17_NDAS_LS_ENHC.json"),
    ),
    (
        "2D_S17_NDAS_NS_ENHC",
        include_str!("../strategies/2D_S17_NDAS_NS_ENHC.json"),
    ),
    (
        "6D_H17_DAS_LS_ENHC",
        include_str!("../strategies/6D_H17_DAS_LS_ENHC.json"),
    ),
    (
        "6D_H17_DAS_NS_ENHC",
        include_str!("../strategies/6D_H17_DAS_NS_ENHC.json"),
    ),
    (
        "6D_H17_NDAS_LS_ENHC",
        include_str!("../strategies/6D_H17_NDAS_LS_ENHC.json"),
    ),
    (
        "6D_H17_NDAS_NS_ENHC",
        include_str!("../strategies/6D_H17_NDAS_NS_ENHC.json"),
    ),
    (
        "6D_S17_DAS_LS_ENHC",
        include_str!("../strategies/6D_S17_DAS_LS_ENHC.json"),
    ),
    (
        "6D_S17_DAS_NS_ENHC",
        include_str!("../strategies/6D_S17_DAS_NS_ENHC.json"),
    ),
    (
        "6D_S17_NDAS_LS_ENHC",
        include_str!("../strategies/6D_S17_NDAS_LS_ENHC.json"),
    ),
    (
        "6D_S17_NDAS_NS_ENHC",
        include_str!("../strategies/6D_S17_NDAS_NS_ENHC.json"),
    ),
];

fn range_keys(from: u32, to: u32) -> Vec<String> {
    (from..=to).map(|i| i.to_string()).collect()
}

/// Validates a chart: required rows present, every row has all upcards, codes legal for the section.
pub fn validate_strategy_file(file: &StrategyFile, label: &str) -> Result<(), String> {
    let mut pair_rows = range_keys(2, 10);
    pair_rows.push("A".to_string());
    let sections: [(&str, &FileRows, Vec<String>, &[&str]); 3] = [
        ("hard", &file.actions.hard, range_keys(5, 21), &HARD_CODES),
        ("soft", &file.actions.soft, range_keys(13, 21), &HARD_CODES),
        ("pair", &file.actions.pair, pair_rows, &PAIR_CODES),
    ];
    for (section, rows, required, allowed) in sections {
        for key in &required {
            if !rows.contains_key(key) {
                return Err(format!("{label}: {section} row '{key}' is missing"));
            }
        }
        for (key, row) in rows {
            for upcard in UPCARDS {
                let Some(code) = row.get(upcard) else {
                    return Err(format!(
                        "{label}: {section} row '{key}' lacks upcard '{upcard}'"
                    ));
                };
                if !allowed.contains(&code.as_str()) {
                    return Err(format!(
                        "{label}: invalid code '{code}' in {section} row '{key}' upcard '{upcard}'"
                    ));
                }
            }
        }
    }
    Ok(())
}

fn copy_rows(rows: &FileRows, label: &str) -> Result<StrategyRows, String> {
    let mut out = StrategyRows::new();
    for (key, row) in rows {
        let mut copied = BTreeMap::new();
        for (dealer, code) in row {
            let action = StrategyAction::from_code(code).ok_or_else(|| {
                format!("{label}: invalid code '{code}' in row '{key}' upcard '{dealer}'")
            })?;
            copied.insert(dealer.clone(), action);
        }
        out.insert(key.clone(), copied);
    }
    Ok(out)
}

fn hit_row() -> BTreeMap<String, StrategyAction> {
    UPCARDS
        .iter()
        .map(|upcard| (upcard.to_string(), StrategyAction::H))
        .collect()
}

fn describe(
    decks: &str,
    dealer_stands_17: bool,
    das: bool,
    surrender: bool,
    european: bool,
) -> String {
    format!(
        "{decks}, {}, {}, {}{}",
        if dealer_stands_17 { "S17" } else { "H17" },
        if das { "DAS" } else { "NDAS" },
        if surrender { "LS" } else { "NS" },
        if european { ", ENHC" } else { "" },
    )
}

fn peek_style_meta(peek_style: PeekStyle) -> &'static str {
    match peek_style {
        PeekStyle::American => "American",
        PeekStyle::European => "European",
    }
}

fn meta_summary(meta: &StrategyMeta) -> String {
    let lo = meta.decks.first().copied().unwrap_or(0);
    let hi = meta.decks.get(1).copied().unwrap_or(0);
    let decks = if lo == 1 && hi == 1 {
        "1 deck".to_string()
    } else if lo == hi {
        format!("{lo} decks")
    } else {
        format!("{lo}-{hi} decks")
    };
    describe(
        &decks,
        meta.dealer_stands_on_soft_17,
        meta.double_after_split_allowed,
        meta.surrender_allowed,
        meta.peek_style == peek_style_meta(PeekStyle::European),
    )
}

fn rules_summary(rules: &BlackjackRules) -> String {
    describe(
        &format!(
            "{} {}",
            rules.deck_count,
            if rules.deck_count == 1 {
                "deck"
            } else {
                "decks"
            }
        ),
        !rules.dealer_hits_soft17,
        rules.double_after_split,
        rules.late_surrender,
        rules.peek_style == PeekStyle::European,
    )
}

/// Converts a strategy file to the internal format (codes kept verbatim), adding the always-hit
/// rows for hard 4 and soft 12 unless the file defines them.
pub fn convert_strategy_file(
    file: &StrategyFile,
    label: &str,
) -> Result<BasicStrategyData, String> {
    validate_strategy_file(file, label)?;
    let summary = meta_summary(&file.meta);
    let mut hard_totals = copy_rows(&file.actions.hard, label)?;
    hard_totals.entry("4".to_string()).or_insert_with(hit_row);
    let mut soft_totals = copy_rows(&file.actions.soft, label)?;
    soft_totals.entry("12".to_string()).or_insert_with(hit_row);
    Ok(BasicStrategyData {
        name: format!("Basic Strategy - {summary}"),
        summary,
        hard_totals,
        soft_totals,
        pairs: copy_rows(&file.actions.pair, label)?,
    })
}

/// Parses one embedded chart.
pub fn parse_strategy_file(json: &str, label: &str) -> Result<StrategyFile, String> {
    serde_json::from_str(json).map_err(|error| format!("{label}: {error}"))
}

fn chart(file: &'static str, json: &str) -> Result<StrategyChart, String> {
    let strategy_file = parse_strategy_file(json, file)?;
    let data = convert_strategy_file(&strategy_file, file)?;
    let strategy = Arc::new(OptimizedBasicStrategy::new(&data));
    Ok(StrategyChart {
        file,
        meta: strategy_file.meta,
        data,
        strategy,
    })
}

fn matches(chart: &StrategyChart, rules: &BlackjackRules) -> bool {
    let meta = &chart.meta;
    meta.peek_style == peek_style_meta(rules.peek_style)
        && meta.decks.len() >= 2
        && meta.decks[0] <= rules.deck_count
        && rules.deck_count <= meta.decks[1]
        && meta.dealer_stands_on_soft_17 == !rules.dealer_hits_soft17
        && meta.double_after_split_allowed == rules.double_after_split
        && meta.surrender_allowed == rules.late_surrender
}

/// Selects the single chart matching the rules from `charts`. Zero or several matches is an error.
pub fn select_chart_from<'a>(
    charts: &'a [StrategyChart],
    rules: &BlackjackRules,
) -> Result<&'a StrategyChart, String> {
    let found: Vec<&StrategyChart> = charts
        .iter()
        .filter(|chart| matches(chart, rules))
        .collect();
    match found.as_slice() {
        [] => Err(format!("No strategy chart for {}", rules_summary(rules))),
        [only] => Ok(only),
        many => Err(format!(
            "Multiple strategy charts for {}: {}",
            rules_summary(rules),
            many.iter()
                .map(|chart| chart.file)
                .collect::<Vec<_>>()
                .join(", "),
        )),
    }
}

/// Every rule combination the UI can produce that affects chart selection (48).
pub fn ui_rule_combinations() -> Vec<BlackjackRules> {
    let mut combinations = Vec::new();
    for peek_style in PEEK_STYLES {
        for deck_count in DECK_COUNTS {
            for dealer_hits_soft17 in [true, false] {
                for double_after_split in [true, false] {
                    for late_surrender in [true, false] {
                        combinations.push(BlackjackRules {
                            peek_style,
                            deck_count,
                            dealer_hits_soft17,
                            double_after_split,
                            late_surrender,
                            ..DEFAULT_RULES
                        });
                    }
                }
            }
        }
    }
    combinations
}

fn load_charts() -> Result<Vec<StrategyChart>, String> {
    let charts = STRATEGY_SOURCES
        .iter()
        .map(|(file, json)| chart(file, json))
        .collect::<Result<Vec<_>, String>>()?;
    // Fail if any UI rule combination has no chart or an ambiguous one.
    for rules in ui_rule_combinations() {
        select_chart_from(&charts, &rules)?;
    }
    Ok(charts)
}

static STRATEGY_CHARTS: LazyLock<Result<Vec<StrategyChart>, String>> = LazyLock::new(load_charts);

/// All registered charts. A defective chart, or a UI rule combination without exactly one chart,
/// is an error for every caller.
pub fn strategy_charts() -> Result<&'static [StrategyChart], String> {
    match &*STRATEGY_CHARTS {
        Ok(charts) => Ok(charts),
        Err(error) => Err(error.clone()),
    }
}

/// Selects the single registered chart matching the rules.
pub fn select_chart(rules: &BlackjackRules) -> Result<&'static StrategyChart, String> {
    select_chart_from(strategy_charts()?, rules)
}

/// Gets strategy data from the registry based on rules.
pub fn get_strategy_data(rules: &BlackjackRules) -> Result<&'static BasicStrategyData, String> {
    Ok(&select_chart(rules)?.data)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRATEGIES_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/strategies");

    // (file name without extension, JSON text) of every chart in the strategies folder, sorted.
    fn charts_on_disk() -> Vec<(String, String)> {
        let mut charts: Vec<(String, String)> = std::fs::read_dir(STRATEGIES_DIR)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "json")
            })
            .map(|path| {
                let base = path.file_stem().unwrap().to_str().unwrap().to_string();
                (base, std::fs::read_to_string(&path).unwrap())
            })
            .collect();
        charts.sort();
        charts
    }

    fn copy() -> StrategyFile {
        let (file, json) = STRATEGY_SOURCES
            .iter()
            .find(|(file, _)| *file == "6D_H17_DAS_LS-american")
            .unwrap();
        parse_strategy_file(json, file).unwrap()
    }

    #[test]
    fn accepts_all_48_charts() {
        let entries = charts_on_disk();
        assert_eq!(entries.len(), 48);
        for (base, json) in &entries {
            let file = parse_strategy_file(json, base).unwrap();
            assert_eq!(validate_strategy_file(&file, base), Ok(()));
        }
    }

    #[test]
    fn rejects_defective_charts() {
        let mut missing_row = copy();
        missing_row.actions.hard.remove("16");
        let error = validate_strategy_file(&missing_row, "bad-chart").unwrap_err();
        assert_eq!(error, "bad-chart: hard row '16' is missing");

        let mut missing_cell = copy();
        missing_cell.actions.hard.get_mut("16").unwrap().remove("A");
        let error = validate_strategy_file(&missing_cell, "bad-chart").unwrap_err();
        assert_eq!(error, "bad-chart: hard row '16' lacks upcard 'A'");

        let mut bad_code = copy();
        bad_code
            .actions
            .hard
            .get_mut("16")
            .unwrap()
            .insert("10".to_string(), "X".to_string());
        let error = validate_strategy_file(&bad_code, "bad-chart").unwrap_err();
        assert_eq!(
            error,
            "bad-chart: invalid code 'X' in hard row '16' upcard '10'"
        );

        let mut pair_code = copy();
        pair_code
            .actions
            .hard
            .get_mut("16")
            .unwrap()
            .insert("10".to_string(), "P".to_string());
        let error = validate_strategy_file(&pair_code, "bad-chart").unwrap_err();
        assert!(error.contains("bad-chart"), "{error}");

        for defective in [&missing_row, &missing_cell, &bad_code, &pair_code] {
            assert!(
                convert_strategy_file(defective, "bad-chart")
                    .unwrap_err()
                    .contains("bad-chart")
            );
        }
    }

    #[test]
    fn rejects_text_that_is_not_a_chart() {
        assert!(
            parse_strategy_file("{", "bad-chart")
                .unwrap_err()
                .starts_with("bad-chart: ")
        );
        assert!(
            parse_strategy_file("{}", "bad-chart")
                .unwrap_err()
                .starts_with("bad-chart: ")
        );
    }

    #[test]
    fn keeps_codes_verbatim() {
        let data = get_strategy_data(&BlackjackRules {
            late_surrender: true,
            ..DEFAULT_RULES
        })
        .unwrap();
        assert_eq!(data.hard_totals["17"]["A"], StrategyAction::Rs);
        assert_eq!(data.pairs["8"]["A"], StrategyAction::Rp);
        assert_eq!(data.soft_totals["18"]["2"], StrategyAction::Ds);
    }

    #[test]
    fn conversion_adds_the_always_hit_rows() {
        let file = copy();
        assert!(!file.actions.hard.contains_key("4"));
        assert!(!file.actions.soft.contains_key("12"));
        let data = convert_strategy_file(&file, "chart").unwrap();
        assert_eq!(data.hard_totals["4"], hit_row());
        assert_eq!(data.soft_totals["12"], hit_row());
        assert_eq!(data.hard_totals["4"].len(), 10);
        assert_eq!(data.hard_totals.len(), file.actions.hard.len() + 1);
        assert_eq!(data.soft_totals.len(), file.actions.soft.len() + 1);
        assert_eq!(data.pairs.len(), file.actions.pair.len());
    }

    #[test]
    fn registers_every_chart_on_disk() {
        let files: Vec<String> = charts_on_disk().into_iter().map(|(base, _)| base).collect();
        assert_eq!(files.len(), 48);
        let mut registered: Vec<&str> = strategy_charts()
            .unwrap()
            .iter()
            .map(|chart| chart.file)
            .collect();
        registered.sort_unstable();
        assert_eq!(files, registered);

        // The embedded text is the text on disk
        let mut sources = STRATEGY_SOURCES
            .map(|(file, json)| (file.to_string(), json.to_string()))
            .to_vec();
        sources.sort();
        assert_eq!(sources, charts_on_disk());
    }

    #[test]
    fn file_name_agrees_with_meta_for_every_chart() {
        for chart in strategy_charts().unwrap() {
            let (stem, peek_style) = if let Some(stem) = chart.file.strip_suffix("-american") {
                (stem, "American")
            } else if let Some(stem) = chart.file.strip_suffix("_ENHC") {
                (stem, "European")
            } else {
                panic!("unexpected chart file name {}", chart.file);
            };
            let parts: Vec<&str> = stem.split('_').collect();
            assert_eq!(parts.len(), 4, "{}", chart.file);
            let decks = match parts[0] {
                "1D" => [1, 1],
                "2D" => [2, 2],
                "6D" => [4, 8],
                other => panic!("unexpected deck part {other} in {}", chart.file),
            };
            assert!(["H17", "S17"].contains(&parts[1]), "{}", chart.file);
            assert!(["DAS", "NDAS"].contains(&parts[2]), "{}", chart.file);
            assert!(["LS", "NS"].contains(&parts[3]), "{}", chart.file);
            assert_eq!(chart.meta.decks, decks, "{}", chart.file);
            assert_eq!(
                chart.meta.dealer_stands_on_soft_17,
                parts[1] == "S17",
                "{}",
                chart.file
            );
            assert_eq!(
                chart.meta.double_after_split_allowed,
                parts[2] == "DAS",
                "{}",
                chart.file
            );
            assert_eq!(
                chart.meta.surrender_allowed,
                parts[3] == "LS",
                "{}",
                chart.file
            );
            assert_eq!(chart.meta.peek_style, peek_style, "{}", chart.file);
        }
    }

    #[test]
    fn selects_exactly_one_chart_for_all_48_ui_rule_combinations() {
        let combinations = ui_rule_combinations();
        assert_eq!(combinations.len(), 48);
        let charts = strategy_charts().unwrap();
        let mut files = std::collections::BTreeSet::new();
        for rules in &combinations {
            let matching: Vec<&StrategyChart> = charts
                .iter()
                .filter(|c| {
                    c.meta.peek_style
                        == if rules.peek_style == PeekStyle::European {
                            "European"
                        } else {
                            "American"
                        }
                        && c.meta.decks[0] <= rules.deck_count
                        && rules.deck_count <= c.meta.decks[1]
                        && c.meta.dealer_stands_on_soft_17 == !rules.dealer_hits_soft17
                        && c.meta.double_after_split_allowed == rules.double_after_split
                        && c.meta.surrender_allowed == rules.late_surrender
                })
                .collect();
            assert_eq!(matching.len(), 1);
            let chart = select_chart(rules).unwrap();
            assert!(std::ptr::eq(chart, matching[0]));
            assert!(std::ptr::eq(get_strategy_data(rules).unwrap(), &chart.data));
            assert_eq!(
                chart.meta.dealer_stands_on_soft_17,
                !rules.dealer_hits_soft17
            );
            assert_eq!(
                chart.meta.double_after_split_allowed,
                rules.double_after_split
            );
            assert_eq!(chart.meta.surrender_allowed, rules.late_surrender);
            assert!(chart.meta.decks[0] <= rules.deck_count);
            assert!(chart.meta.decks[1] >= rules.deck_count);
            files.insert(chart.file);
        }
        assert_eq!(files.len(), 48);
    }

    #[test]
    fn fails_on_uncovered_rules() {
        let error = select_chart(&BlackjackRules {
            deck_count: 3,
            ..DEFAULT_RULES
        })
        .unwrap_err();
        assert_eq!(error, "No strategy chart for 3 decks, H17, DAS, NS");
        let european = BlackjackRules {
            deck_count: 3,
            peek_style: PeekStyle::European,
            late_surrender: true,
            ..DEFAULT_RULES
        };
        assert_eq!(
            get_strategy_data(&european).unwrap_err(),
            "No strategy chart for 3 decks, H17, DAS, LS, ENHC"
        );
        assert!(
            select_chart_from(&[], &DEFAULT_RULES)
                .unwrap_err()
                .starts_with("No strategy chart for")
        );
    }

    #[test]
    fn fails_on_ambiguous_rules() {
        let charts = strategy_charts().unwrap();
        let doubled: Vec<StrategyChart> = charts.iter().chain(charts).cloned().collect();
        assert_eq!(
            select_chart_from(&doubled, &DEFAULT_RULES).unwrap_err(),
            "Multiple strategy charts for 6 decks, H17, DAS, NS: 6D_H17_DAS_NS-american, 6D_H17_DAS_NS-american",
        );
    }

    #[test]
    fn derives_exact_names_from_meta() {
        let name = |rules: BlackjackRules| get_strategy_data(&rules).unwrap().name.clone();
        assert_eq!(
            name(BlackjackRules {
                deck_count: 1,
                ..DEFAULT_RULES
            }),
            "Basic Strategy - 1 deck, H17, DAS, NS"
        );
        let d = get_strategy_data(&BlackjackRules {
            deck_count: 2,
            dealer_hits_soft17: false,
            double_after_split: false,
            late_surrender: true,
            ..DEFAULT_RULES
        })
        .unwrap();
        assert_eq!(d.name, "Basic Strategy - 2 decks, S17, NDAS, LS");
        assert_eq!(d.summary, "2 decks, S17, NDAS, LS");
        assert_eq!(
            name(DEFAULT_RULES),
            "Basic Strategy - 4-8 decks, H17, DAS, NS"
        );
        assert_eq!(
            name(BlackjackRules {
                late_surrender: true,
                ..DEFAULT_RULES
            }),
            "Basic Strategy - 4-8 decks, H17, DAS, LS",
        );
        assert_eq!(
            name(BlackjackRules {
                peek_style: PeekStyle::European,
                ..DEFAULT_RULES
            }),
            "Basic Strategy - 4-8 decks, H17, DAS, NS, ENHC",
        );
    }
}
