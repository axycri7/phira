//! Chart parsers
use anyhow::{Context, Result};
use std::io::Cursor;

use crate::{bin::BinaryReader, core::Chart, fs::FileSystem, info::ChartFormat};

prpr_l10n::tl_file!("parser" ptl);

mod extra;
pub use extra::parse_extra;

mod pec;
pub use pec::parse_pec;

mod pgr;
pub use pgr::parse_phigros;

mod rpe;
pub use rpe::{lint, parse_rpe, RPE_HEIGHT, RPE_WIDTH};

#[derive(Debug, Default)]
pub struct ParseWarnings {
    pub has_new_speed_events: bool,
    pub has_attach_ui: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ParseOptions {
    pub use_rpe_170_speed: bool,
}

fn chart_source_text(bytes: &[u8]) -> Result<&str> {
    std::str::from_utf8(bytes).context("chart is not valid UTF-8")
}

pub async fn parse_chart_bytes(
    bytes: &[u8],
    format: ChartFormat,
    fs: &mut dyn FileSystem,
    extra: crate::core::ChartExtra,
    options: ParseOptions,
) -> Result<Chart> {
    tracing::trace!(?format, bytes = bytes.len(), "parse chart bytes");
    match format {
        ChartFormat::Rpe => parse_rpe(chart_source_text(bytes)?, fs, extra, options.use_rpe_170_speed).await,
        ChartFormat::Pgr => parse_phigros(chart_source_text(bytes)?, extra),
        ChartFormat::Pec => parse_pec(chart_source_text(bytes)?, extra),
        ChartFormat::Pbc => {
            let mut r = BinaryReader::new(Cursor::new(bytes));
            r.read()
        }
    }
}

pub fn infer_chart_format_bytes(explicit: Option<&ChartFormat>, bytes: &[u8]) -> ChartFormat {
    explicit.cloned().unwrap_or_else(|| match chart_source_text(bytes) {
        Ok(text) if text.starts_with('{') && text.contains("\"META\"") => ChartFormat::Rpe,
        Ok(text) if text.starts_with('{') => ChartFormat::Pgr,
        Ok(_) => ChartFormat::Pec,
        Err(_) => ChartFormat::Pbc,
    })
}

pub(crate) fn process_lines(v: &mut [crate::core::JudgeLine]) {
    use crate::ext::NotNanExt;
    use std::collections::HashMap;

    let total_notes = v.iter().map(|line| line.notes.len()).sum();
    let mut counts = HashMap::with_capacity(total_notes);
    for note in v.iter().flat_map(|line| line.notes.iter()) {
        let count = counts.entry(note.time.not_nan()).or_insert(0_u8);
        *count = 2_u8.min(*count + 1);
    }
    for note in v.iter_mut().flat_map(|line| line.notes.iter_mut()) {
        note.multiple_hint = counts.get(&note.time.not_nan()).copied().unwrap_or_default() > 1;
    }
}

#[rustfmt::skip]
pub const RPE_TWEEN_MAP: [crate::core::TweenId; 30] = {
    use crate::core::{easing_from as e, TweenMajor::*, TweenMinor::*};
    [
        2, 2, // linear
        e(Sine, Out), e(Sine, In),
        e(Quad, Out), e(Quad, In),
        e(Sine, InOut), e(Quad, InOut),
        e(Cubic, Out), e(Cubic, In),
        e(Quart, Out), e(Quart, In),
        e(Cubic, InOut), e(Quart, InOut),
        e(Quint, Out), e(Quint, In),
        e(Expo, Out), e(Expo, In),
        e(Circ, Out), e(Circ, In),
        e(Back, Out), e(Back, In),
        e(Circ, InOut), e(Back, InOut),
        e(Elastic, Out), e(Elastic, In),
        e(Bounce, Out), e(Bounce, In),
        e(Bounce, InOut), e(Elastic, InOut),
    ]
};
