//! Drive the production finite perturbation model. The independent CSS
//! harness owns edit legality, edit costs, browser observations and scoring.
use omena_cascade::{
    AuthoredPropertyTextV0, CascadeKey, CascadeLevel, GuardedCascadeCandidateV0,
    GuardedCascadeConditionAtomV0, GuardedCascadeFragmentV0, GuardedCascadeSpecificityExactnessV0,
    LayerOrdinal, Specificity, at_rule_nesting_order_for_fragment_v0,
    compute_guarded_cascade_robustness_radius_v0, guarded_cascade_perturbation_cost_model_v0,
    normalized_layer_rank,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, BufRead},
    time::Instant,
};
#[derive(Deserialize)]
struct Row {
    id: u32,
    important: bool,
    layer: Option<i32>,
    classes: u32,
    guard: Option<String>,
}
#[derive(Deserialize)]
struct Case {
    declarations: Vec<Row>,
    environment: BTreeMap<String, bool>,
    cost: String,
}
fn run(c: Case) -> Result<Value, String> {
    let candidates = c.declarations.iter().enumerate().map(|(i, d)| {
        let key = CascadeKey::new(
            if d.important {
                CascadeLevel::AuthorImportant
            } else {
                CascadeLevel::AuthorNormal
            },
            normalized_layer_rank(d.important, d.layer.and_then(LayerOrdinal::new)),
            0,
            Specificity::new(0, d.classes, 0),
            i as u32,
        );
        GuardedCascadeCandidateV0::new(
            d.id,
            "div.a.b",
            AuthoredPropertyTextV0::new("color"),
            key,
            GuardedCascadeSpecificityExactnessV0::Exact,
            0,
            d.guard
                .iter()
                .map(|g| GuardedCascadeConditionAtomV0::media(g.as_str(), [i as u32], true))
                .collect(),
        )
    });
    let f = GuardedCascadeFragmentV0::admit(c.environment.keys().cloned(), candidates)
        .map_err(|e| format!("{e:?}"))?;
    let order = at_rule_nesting_order_for_fragment_v0(&f).map_err(|e| format!("{e:?}"))?;
    let assignment = order
        .atoms()
        .iter()
        .map(|a| c.environment[a])
        .collect::<Vec<_>>();
    let mut model = guarded_cascade_perturbation_cost_model_v0();
    let specific = match c.cost.as_str() {
        "weighted" => 2,
        "unit" => 1,
        "overflow" => u32::MAX,
        "zero" => 0,
        _ => return Err("invalid cost".to_string()),
    };
    model.add_class = specific;
    model.remove_class = specific;
    model.increase_specificity = specific;
    model.move_source_order = specific;
    model.move_layer = specific;
    if c.cost == "overflow" {
        model.toggle_important = u32::MAX;
    }
    let start = Instant::now();
    let report = compute_guarded_cascade_robustness_radius_v0(&f, &assignment, &model)
        .map_err(|e| e.to_string())?;
    Ok(
        json!({"elapsedUs":start.elapsed().as_micros(),"report":report,"costs":model,"order":order.atoms(),"assignment":assignment}),
    )
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    for line in io::stdin().lock().lines() {
        println!(
            "{}",
            run(serde_json::from_str(&line?)?).unwrap_or_else(|e| json!({"error":e}))
        );
    }
    Ok(())
}
