/*
 * Copyright 2025 Stéphane Berruer
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
//! Les plages lexicales permettent de modifier un membre sans régénérer le template.
//! Les positions renvoyées sont en UTF-16, comme les indices des chaînes JavaScript.
use crate::{
    ast::{Expr, Statement},
    lexer::{Lexer, Spanned, Token},
    semantic::type_util::format_field_type,
};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct Range {
    start: usize,
    end: usize,
}

#[derive(Serialize)]
pub struct Field {
    name: String,
    field_type: String,
    default_value: String,
    block_initializer: bool,
    historized: Option<String>,
    published: bool,
    range: Range,
}

#[derive(Serialize)]
pub struct Method {
    name: String,
    signature: String,
    body: String,
    range: Range,
    signature_range: Range,
    body_range: Range,
}

#[derive(Serialize)]
pub struct Document {
    pub name: String,
    pub parent: Option<String>,
    pub locked: bool,
    header_range: Range,
    insert_range: Range,
    fields: Vec<Field>,
    methods: Vec<Method>,
    alarms: Vec<Alarm>,
}

#[derive(Serialize)]
struct Alarm {
    name: String,
    priority: Option<String>,
    display_options: BTreeMap<String, DisplayOption>,
    other_options: Vec<String>,
    condition: String,
    blocks: Option<Condition>,
    range: Range,
}

#[derive(Serialize)]
struct DisplayOption {
    value: String,
    source: String,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Condition {
    Logic {
        operator: &'static str,
        left: Box<Self>,
        right: Box<Self>,
    },
    Not {
        child: Box<Self>,
    },
    Comparison {
        operator: &'static str,
        left: String,
        right: String,
    },
    Value {
        value: String,
    },
}

fn operand(expr: &Expr) -> Option<String> {
    Some(match expr {
        Expr::Identifier(name) => name.clone(),
        Expr::FieldAccess(base, field)
            if matches!(base.as_ref(), Expr::Identifier(_) | Expr::FieldAccess(..)) =>
        {
            format!("{}.{field}", operand(base)?)
        }
        Expr::Integer(value) => value.to_string(),
        Expr::Float(value) if value.is_finite() => {
            let text = value.to_string();
            if text.contains('.') {
                text
            } else {
                format!("{text}.0")
            }
        }
        Expr::Sub(left, right)
            if matches!(left.as_ref(), Expr::Integer(0))
                && matches!(right.as_ref(), Expr::Integer(_) | Expr::Float(_)) =>
        {
            format!("-{}", operand(right)?)
        }
        Expr::Boolean(value) => value.to_string(),
        Expr::String(value) => {
            let encoded = value.replace('\\', "\\\\").replace('"', "\\\"");
            let text = format!("\"{encoded}\"");
            // Use the language lexer to check that the literal round-trips.
            match Lexer::new(&text).next()? {
                Ok((_, Token::StringLiteral(decoded), _)) if decoded == *value => text,
                _ => return None,
            }
        }
        Expr::Null => "null".into(),
        _ => return None,
    })
}

fn condition_blocks(expr: &Expr) -> Option<Condition> {
    let (operator, left, right) = match expr {
        Expr::And(left, right) | Expr::Or(left, right) => {
            return Some(Condition::Logic {
                operator: if matches!(expr, Expr::And(..)) {
                    "AND"
                } else {
                    "OR"
                },
                left: Box::new(condition_blocks(left)?),
                right: Box::new(condition_blocks(right)?),
            })
        }
        Expr::Not(child) => {
            return Some(Condition::Not {
                child: Box::new(condition_blocks(child)?),
            })
        }
        Expr::Less(left, right) => ("<", left, right),
        Expr::Greater(left, right) => (">", left, right),
        Expr::LessEqual(left, right) => ("<=", left, right),
        Expr::GreaterEqual(left, right) => (">=", left, right),
        Expr::Equal(left, right) => ("==", left, right),
        Expr::NotEqual(left, right) => ("!=", left, right),
        _ => {
            return Some(Condition::Value {
                value: operand(expr)?,
            })
        }
    };
    Some(Condition::Comparison {
        operator,
        left: operand(left)?,
        right: operand(right)?,
    })
}

fn range(code: &str, start: usize, end: usize) -> Range {
    Range {
        start: code[..start].encode_utf16().count(),
        end: code[..end].encode_utf16().count(),
    }
}

fn closing(tokens: &[Spanned<Token>], open: usize) -> Result<usize, String> {
    let mut depth = 0;
    for (index, (_, token, _)) in tokens.iter().enumerate().skip(open) {
        match token {
            Token::LBrace => depth += 1,
            Token::RBrace => {
                depth -= 1;
                if depth == 0 {
                    return Ok(index);
                }
            }
            _ => {}
        }
    }
    Err("Accolade fermante manquante".into())
}

pub(super) fn describe(code: &str) -> Result<Document, String> {
    let statements = crate::validation::parse_code(code)?;
    let [Statement::TemplateDef(template)] = statements.as_slice() else {
        return Err("La vue graphique attend un seul template. Le code reste disponible.".into());
    };
    let tokens: Vec<_> = Lexer::new(code).collect::<Result<_, _>>()?;
    let keyword = tokens
        .iter()
        .position(|(_, t, _)| *t == Token::Template)
        .ok_or("Template manquant")?;
    let open = tokens
        .iter()
        .position(|(_, t, _)| *t == Token::LBrace)
        .ok_or("Corps manquant")?;
    let close = closing(&tokens, open)?;
    let mut document = Document {
        name: template.name.clone(),
        parent: template.parent.clone(),
        locked: template.locked,
        // L'annotation de version et « locked » restent en dehors de la zone éditée.
        header_range: range(code, tokens[keyword].0, tokens[open].0),
        insert_range: range(code, tokens[close].0, tokens[close].0),
        fields: vec![],
        methods: vec![],
        alarms: vec![],
    };
    let mut i = open + 1;
    while i < close {
        let start = i;
        match &tokens[i].1 {
            Token::Attribute | Token::Alarm => {
                let mut end = i + 1;
                while end < close && tokens[end].1 != Token::Semicolon {
                    if tokens[end].1 == Token::LBrace {
                        end = closing(&tokens, end)?;
                    }
                    end += 1;
                }
                if end >= close {
                    return Err("Point-virgule manquant".into());
                }
                if tokens[i].1 == Token::Attribute {
                    let field = template
                        .fields
                        .get(document.fields.len())
                        .ok_or("Attribut manquant")?;
                    let initializer = (i..end)
                        .find(|&n| matches!(tokens[n].1, Token::Equals | Token::LBrace));
                    let block_initializer = initializer.is_some_and(|n| tokens[n].1 == Token::LBrace);
                    document.fields.push(Field {
                        name: field.name.clone(),
                        field_type: format_field_type(&field.field_type),
                        default_value: initializer
                            .map(|n| {
                                let start = if block_initializer { tokens[n].0 } else { tokens[n].2 };
                                code[start..tokens[end].0].trim().to_string()
                            })
                            .unwrap_or_default(),
                        block_initializer,
                        historized: field.metadata.historized.as_ref().map(|history| history.declaration()),
                        published: field.metadata.published,
                        range: range(code, tokens[start].0, tokens[end].2),
                    });
                } else {
                    let alarm = template
                        .alarms
                        .get(document.alarms.len())
                        .ok_or("Alarme manquante")?;
                    let when = (i..end)
                        .find(|&n| tokens[n].1 == Token::When)
                        .ok_or("Condition manquante")?;
                    let mut priority = None;
                    let mut display_options = BTreeMap::new();
                    let mut other_options = Vec::new();
                    for (index, (name, value)) in alarm.properties.iter().enumerate() {
                        // After the opening parenthesis, each option is key, colon, value.
                        let key = i + 3 + index * 4;
                        if name == "priority" {
                            if let Expr::Integer(value) = value {
                                priority = Some(value.to_string());
                            }
                        } else {
                            let source = code[tokens[key].0..tokens[key + 2].2].to_string();
                            if let (
                                "label" | "normal_label" | "fault_label" | "severity",
                                Expr::String(value),
                            ) = (name.as_str(), value)
                            {
                                display_options.insert(
                                    name.clone(),
                                    DisplayOption {
                                        value: value.clone(),
                                        source,
                                    },
                                );
                            } else {
                                other_options.push(source);
                            }
                        }
                    }
                    document.alarms.push(Alarm {
                        name: alarm.name.clone(),
                        priority,
                        display_options,
                        other_options,
                        condition: code[tokens[when].2..tokens[end].0].trim_start().to_string(),
                        blocks: condition_blocks(&alarm.condition),
                        range: range(code, tokens[start].0, tokens[end].2),
                    });
                }
                i = end + 1;
            }
            Token::Function => {
                let body_open = (i..close)
                    .find(|&n| tokens[n].1 == Token::LBrace)
                    .ok_or("Corps de méthode manquant")?;
                let end = closing(&tokens, body_open)?;
                let method = template
                    .methods
                    .get(document.methods.len())
                    .ok_or("Méthode manquante")?;
                document.methods.push(Method {
                    name: method.name.clone(),
                    signature: code[tokens[start].0..tokens[body_open].0]
                        .trim()
                        .to_string(),
                    body: code[tokens[body_open].2..tokens[end].0].to_string(),
                    range: range(code, tokens[start].0, tokens[end].2),
                    signature_range: range(code, tokens[start].0, tokens[body_open].0),
                    body_range: range(code, tokens[body_open].2, tokens[end].0),
                });
                i = end + 1;
            }
            _ => return Err("Membre de template non reconnu".into()),
        }
    }
    Ok(document)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_template_field_block_initializers() {
        let doc = describe(r#"template Pump {
            attribute published drive: Inverseur { enabled: true };
            attribute table: map<string, int> = {};
        }"#).unwrap();
        assert!(doc.fields[0].block_initializer);
        assert_eq!(doc.fields[0].default_value, "{ enabled: true }");
        assert!(!doc.fields[1].block_initializer);
        assert_eq!(doc.fields[1].default_value, "{}");
    }

    #[test]
    fn preserves_comments_nested_bodies_and_unicode_offsets() {
        let code = "// été 🦀\ntemplate Pump extends Base {\n// champ\nattribute published name: string = \"🦀;}\";\nfunction run(x: int): int {\n// intact\nif (x > 0) { return x; } return 0;\n}\nalarm valid when true;\n}";
        let model = describe(code).unwrap();
        assert_eq!(model.parent.as_deref(), Some("Base"));
        assert_eq!(model.fields[0].default_value, "\"🦀;}\"");
        assert!(model.methods[0].body.contains("// intact"));
        let utf16: Vec<_> = code.encode_utf16().collect();
        let r = &model.methods[0].body_range;
        assert_eq!(
            String::from_utf16(&utf16[r.start..r.end]).unwrap(),
            model.methods[0].body
        );
        assert_eq!(model.alarms[0].name, "valid");
        assert_eq!(model.alarms[0].condition, "true");
    }

    #[test]
    fn reconstructs_nested_alarm_blocks_from_source() {
        let code = "template Pump { alarm overheat(label: \"Chaud\", priority: 9007199254740993) when ((temperature >= 80.0) && (!(stopped) || (pressure < -2))); alarm advanced when check(); }";
        let model = describe(code).unwrap();
        let alarm = &model.alarms[0];
        assert_eq!(alarm.priority.as_deref(), Some("9007199254740993"));
        assert!(alarm.other_options.is_empty());
        assert_eq!(alarm.display_options["label"].value, "Chaud");
        assert_eq!(alarm.display_options["label"].source, "label: \"Chaud\"");
        assert_eq!(
            serde_json::to_value(&alarm.blocks).unwrap(),
            serde_json::json!({
                "kind": "logic", "operator": "AND",
                "left": { "kind": "comparison", "operator": ">=", "left": "temperature", "right": "80.0" },
                "right": {
                    "kind": "logic", "operator": "OR",
                    "left": { "kind": "not", "child": { "kind": "value", "value": "stopped" } },
                    "right": { "kind": "comparison", "operator": "<", "left": "pressure", "right": "-2" }
                }
            })
        );
        assert_eq!(&code[alarm.range.start..alarm.range.end], "alarm overheat(label: \"Chaud\", priority: 9007199254740993) when ((temperature >= 80.0) && (!(stopped) || (pressure < -2)));");
        assert!(model.alarms[1].blocks.is_none());
        assert_eq!(model.alarms[1].condition, "check()");
    }

    #[test]
    fn reads_escaped_and_empty_alarm_display_options() {
        let model = describe(r#"template Pump {
            alarm test(label: "Pompe \"A\"", normal_label: "", fault_label: "Arrêt\nurgent", severity: "high") when true;
        }"#).unwrap();
        let options = &model.alarms[0].display_options;
        assert_eq!(options["label"].value, "Pompe \"A\"");
        assert_eq!(options["normal_label"].value, "");
        assert_eq!(options["fault_label"].value, "Arrêt\nurgent");
        assert_eq!(options["severity"].value, "high");
    }

    #[test]
    fn rejects_multiple_definitions_and_invalid_drafts() {
        assert!(describe("template A {} template B {}").is_err());
        assert!(describe("template A { function run() { return ; }").is_err());
    }
}
