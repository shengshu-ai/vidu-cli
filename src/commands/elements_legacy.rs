//! First-generation metadata update construction, preserving the V1 audit context.
use serde_json::{json, Value};

fn validate_update_args(
    name: Option<&str>,
    labels: &[String],
    clear_labels: bool,
    recaption: Option<&str>,
) -> Result<(), String> {
    if clear_labels && !labels.is_empty() {
        return Err("--label and --clear-labels are mutually exclusive".into());
    }
    if name.is_none() && labels.is_empty() && !clear_labels && recaption.is_none() {
        return Err("Specify at least one update".into());
    }
    if labels.len() > 20
        || labels
            .iter()
            .any(|id| id.parse::<i64>().map_or(true, |id| id <= 0))
    {
        return Err("--label requires a positive label ID; at most 20 labels are supported".into());
    }
    if let Some(description) = recaption {
        if description.is_empty() || description.chars().count() > 1280 {
            return Err("--recaption must contain 1-1280 characters".into());
        }
    }
    Ok(())
}

pub(super) fn update_body(
    element_id: &str,
    name: Option<&str>,
    labels: &[String],
    clear_labels: bool,
    recaption: Option<&str>,
    current: Option<&Value>,
) -> Result<Value, String> {
    validate_update_args(name, labels, clear_labels, recaption)?;
    let current = current
        .filter(|value| value.is_object())
        .ok_or("Missing current element in detail response; refusing to update")?;
    let current_name = name
        .or_else(|| current.get("name").and_then(Value::as_str))
        .ok_or("Missing current element name in detail response; refusing to update")?;
    let mut caption = current
        .get("recaption")
        .filter(|value| value.is_object())
        .cloned()
        .ok_or("Missing valid current recaption in detail response; refusing to update")?;
    // PatchAudit reads name and recaption even when they are absent from the mask.
    // Carry the current values for audit context without widening the update mask.
    let mut element = json!({"id": element_id, "name": current_name});
    let mut mask = Vec::new();
    if name.is_some() {
        mask.push("name");
    }
    if !labels.is_empty() || clear_labels {
        element["labels"] = json!(labels
            .iter()
            .map(|id| json!({"id": id}))
            .collect::<Vec<_>>());
        mask.push("labels");
    }
    if let Some(description) = recaption {
        // The backend supports the whole recaption mask only. Preserve its existing style.
        caption["description"] = json!(description);
        mask.push("recaption");
    }
    element["recaption"] = caption;
    if let Some(modality) = current.get("modality") {
        element["modality"] = modality.clone();
    }
    // Protobuf JSON encodes FieldMask as a comma-separated string.
    Ok(json!({"mask": mask.join(","), "element": element}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_preserves_caption_style_and_replaces_labels() {
        let body = update_body(
            "123",
            Some("新名称"),
            &["91".into(), "92".into()],
            false,
            Some("新描述"),
            Some(&json!({"recaption":{"style":"写实", "description":"旧描述"},"modality":"image"})),
        )
        .unwrap();
        assert_eq!(body["mask"], "name,labels,recaption");
        assert_eq!(
            body["element"]["recaption"],
            json!({"style":"写实","description":"新描述"})
        );
        assert_eq!(body["element"]["labels"], json!([{"id":"91"},{"id":"92"}]));
        assert_eq!(body["element"]["modality"], "image");
    }

    #[test]
    fn update_clear_and_validation() {
        let body = update_body(
            "123",
            None,
            &[],
            true,
            None,
            Some(
                &json!({"name":"current", "recaption":{"style":"realistic","description":"keep"}}),
            ),
        )
        .unwrap();
        assert_eq!(
            body,
            json!({"mask":"labels","element":{"id":"123","name":"current","labels":[],"recaption":{"style":"realistic","description":"keep"}}})
        );
        assert!(update_body("123", None, &[], false, None, None).is_err());
        assert!(update_body("123", None, &["91".into()], true, None, None).is_err());
        assert!(update_body("123", None, &["name".into()], false, None, None).is_err());
        assert!(update_body("123", None, &[], false, Some(""), None).is_err());
    }

    #[test]
    fn every_update_carries_audit_context_without_widening_mask() {
        let current = json!({
            "name":"current", "modality":"image",
            "recaption":{"style":"realistic","description":"keep","extra":"preserved"}
        });
        for (name, labels, clear_labels, description, expected_mask) in [
            (Some("renamed"), vec![], false, None, "name"),
            (None, vec!["91".to_string()], false, None, "labels"),
            (None, vec![], true, None, "labels"),
            (None, vec![], false, Some("new caption"), "recaption"),
        ] {
            let body = update_body(
                "123",
                name,
                &labels,
                clear_labels,
                description,
                Some(&current),
            )
            .unwrap();
            assert_eq!(body["mask"], expected_mask);
            assert_eq!(body["element"]["name"], name.unwrap_or("current"));
            assert_eq!(body["element"]["modality"], "image");
            let mut expected_caption = current["recaption"].clone();
            if let Some(description) = description {
                expected_caption["description"] = json!(description);
            }
            assert_eq!(body["element"]["recaption"], expected_caption);
            assert_eq!(
                body["element"].get("labels").is_some(),
                expected_mask == "labels"
            );
        }
    }

    #[test]
    fn update_rejects_missing_or_invalid_audit_context() {
        for current in [
            None,
            Some(json!(null)),
            Some(json!({"name":"current"})),
            Some(json!({"name":"current","recaption":null})),
            Some(json!({"name":"current","recaption":"invalid"})),
            Some(json!({"name":"current","recaption":[]})),
        ] {
            assert!(update_body("123", Some("new"), &[], false, None, current.as_ref()).is_err());
            assert!(
                update_body("123", None, &[], true, Some("caption"), current.as_ref()).is_err()
            );
        }
        assert!(update_body("123", None, &[], true, None, Some(&json!({"recaption":{}}))).is_err());
        assert!(validate_update_args(Some("new"), &[], false, None).is_ok());
        assert!(validate_update_args(None, &[], true, None).is_ok());
    }
}
