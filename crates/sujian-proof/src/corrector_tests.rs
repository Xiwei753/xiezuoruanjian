use super::*;
use crate::postprocess::Calibrator;
use crate::{CorrectionEngine, NeuralPredictor, PositionPrediction, ProperNameKind};

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct FixedPredictor {
    proposals: Vec<(char, char, f32, f32)>,
    calibrator: Calibrator,
}

impl NeuralPredictor for FixedPredictor {
    fn predict(&self, text: &str) -> Result<Vec<PositionPrediction>, CorrectionError> {
        Ok(text
            .char_indices()
            .filter_map(|(byte, ch)| {
                let &(_, candidate, original_log_probability, candidate_log_probability) = self
                    .proposals
                    .iter()
                    .find(|(original, _, _, _)| *original == ch)?;
                Some(PositionPrediction {
                    start_byte: byte,
                    end_byte: byte + ch.len_utf8(),
                    original: ch,
                    candidate,
                    original_log_probability,
                    candidate_log_probability,
                })
            })
            .collect())
    }

    fn calibrator(&self) -> &Calibrator {
        &self.calibrator
    }
}

fn calibrator() -> Calibrator {
    Calibrator {
        version: "test".to_string(),
        intercept: 0.0,
        margin_weight: 1.0,
        candidate_weight: 0.0,
        threshold: 0.5,
    }
}

fn predictor(proposals: Vec<(char, char, f32, f32)>) -> Arc<dyn NeuralPredictor> {
    Arc::new(FixedPredictor {
        proposals,
        calibrator: calibrator(),
    })
}

fn engine(
    lexicon: Lexicon,
    proposals: Vec<(char, char, f32, f32)>,
) -> Result<CorrectionEngine, CorrectionError> {
    CorrectionEngine::new(
        predictor(proposals),
        lexicon,
        RuleSet::empty(),
        CorrectionConfig::default(),
    )
}

#[test]
fn protected_complete_work_name_is_never_rewritten() -> TestResult {
    let mut lexicon = Lexicon::from_paths(&crate::LexiconPaths::default())?;
    lexicon.insert_protected_word("甲乙".to_string());
    let diagnostics =
        engine(lexicon, vec![('甲', '假', -3.0, -0.1)])?.scan("甲乙走进了房间。")?;
    assert!(diagnostics.is_empty());
    Ok(())
}

#[test]
fn a_confident_unprotected_character_is_reported_with_calibrated_confidence() -> TestResult {
    let lexicon = Lexicon::from_paths(&crate::LexiconPaths::default())?;
    let diagnostics =
        engine(lexicon, vec![('幅', '副', -3.0, -0.1)])?.scan("他画了一幅画。")?;
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.original == "幅"
            && diagnostic.replacement == "副"
            && diagnostic.rule_id == "neural.macbert4csc"
            && diagnostic.confidence.is_some()
    }));
    Ok(())
}

#[test]
fn weak_model_proposals_are_suppressed() -> TestResult {
    let lexicon = Lexicon::from_paths(&crate::LexiconPaths::default())?;
    let diagnostics = engine(lexicon, vec![('她', '他', -0.1, -0.2)])?.scan("她笑了。")?;
    assert!(diagnostics.is_empty());
    Ok(())
}

#[test]
fn confirmed_misspelling_is_an_error_even_when_weak_hints_are_disabled() -> TestResult {
    let mut lexicon = Lexicon::from_paths(&crate::LexiconPaths::default())?;
    lexicon.insert_work_entity("甲乙丙".to_string(), ProperNameKind::Person);
    lexicon.insert_work_entity_misspelling("甲乙丙", "甲乙丁".to_string());
    let config = CorrectionConfig {
        include_weak_hints: false,
        ..CorrectionConfig::default()
    };
    let diagnostics =
        CorrectionEngine::new(predictor(Vec::new()), lexicon, RuleSet::empty(), config)?
            .scan("甲乙丁说道。")?;
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.rule_id == "proper.confirmed_misspelling"
            && diagnostic.replacement == "甲乙丙"
            && diagnostic.severity == "error"
    }));
    Ok(())
}

#[test]
fn rules_only_scans_do_not_require_a_model() -> TestResult {
    let lexicon = Lexicon::from_paths(&crate::LexiconPaths::default())?;
    let diagnostics = CorrectionEngine::rules_only(
        lexicon,
        RuleSet::with_common_rules(),
        CorrectionConfig::default(),
    )?
    .scan("他说。。。")?;
    assert!(diagnostics
        .iter()
        .any(|diagnostic| diagnostic.source == "rule"));
    Ok(())
}
