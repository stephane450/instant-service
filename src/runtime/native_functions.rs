/*
 * Copyright 2025 St├®phane Berruer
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
use crate::ast::{FieldType, Value};
use crate::context::Context;
use std::collections::HashMap;
use std::io::Write;

// Type pour les fonctions natives simples
pub type NativeFunctionImpl = fn(&[Value]) -> Result<Value, String>;

// Type pour les fonctions natives qui ont besoin du contexte
pub type ContextAwareFunctionImpl = fn(&[Value], &mut Context) -> Result<Value, String>;

// Enum pour distinguer les deux types de fonctions natives
#[derive(Copy, Clone)]
pub enum NativeFunctionType {
    Simple(NativeFunctionImpl),
    ContextAware(ContextAwareFunctionImpl),
}

// Structure combinée pour fonction native avec sa signature
#[derive(Clone)]
pub struct NativeFunction {
    pub func: NativeFunctionType,
    pub params: Vec<FieldType>,
    pub return_type: FieldType,
}

impl NativeFunction {
    fn new(func: NativeFunctionImpl, params: Vec<FieldType>, return_type: FieldType) -> Self {
        Self {
            func: NativeFunctionType::Simple(func),
            params,
            return_type,
        }
    }

    fn new_context_aware(
        func: ContextAwareFunctionImpl,
        params: Vec<FieldType>,
        return_type: FieldType,
    ) -> Self {
        Self {
            func: NativeFunctionType::ContextAware(func),
            params,
            return_type,
        }
    }
}

// Enregistrer toutes les fonctions built-in avec leurs signatures
pub fn register_builtins() -> HashMap<String, NativeFunction> {
    let mut builtins = HashMap::new();

    // print(valeur) : void
    builtins.insert(
        "print".to_string(),
        NativeFunction::new_context_aware(
            print,
            vec![FieldType::String], // Accepte tout via conversion
            FieldType::Void,
        ),
    );

    // println(valeur) : void
    builtins.insert(
        "println".to_string(),
        NativeFunction::new_context_aware(println_fn, vec![FieldType::String], FieldType::Void),
    );

    // len(string|list|map|range) : int
    builtins.insert(
        "len".to_string(),
        NativeFunction::new(len, vec![FieldType::String], FieldType::Integer),
    );

    // get(collection, index) : valeur - Acc├¿s par index O(1) pour range
    builtins.insert(
        "get".to_string(),
        NativeFunction::new(
            get_element,
            vec![
                FieldType::List(Box::new(FieldType::Integer)),
                FieldType::Integer,
            ],
            FieldType::Integer,
        ),
    );

    // keys(map) : list - Retourne la liste des cl├®s d'une map
    builtins.insert(
        "keys".to_string(),
        NativeFunction::new(
            map_keys,
            vec![FieldType::Map(
                Box::new(FieldType::String),
                Box::new(FieldType::Integer),
            )],
            FieldType::List(Box::new(FieldType::String)),
        ),
    );

    // values(map) : list - Retourne la liste des valeurs d'une map
    builtins.insert(
        "values".to_string(),
        NativeFunction::new(
            map_values,
            vec![FieldType::Map(
                Box::new(FieldType::String),
                Box::new(FieldType::Integer),
            )],
            FieldType::List(Box::new(FieldType::Integer)),
        ),
    );

    // str(valeur) : string
    builtins.insert(
        "str".to_string(),
        NativeFunction::new(
            to_string,
            vec![FieldType::Integer], // Accepte tout via conversion
            FieldType::String,
        ),
    );

    // num(string) : int
    builtins.insert(
        "num".to_string(),
        NativeFunction::new(to_number, vec![FieldType::String], FieldType::Integer),
    );

    // abs(nombre) : m├¬me type que l'entr├®e
    builtins.insert(
        "abs".to_string(),
        NativeFunction::new(abs, vec![FieldType::Float], FieldType::Float),
    );

    // min(a, b) : m├¬me type
    builtins.insert(
        "min".to_string(),
        NativeFunction::new(
            min,
            vec![FieldType::Float, FieldType::Float],
            FieldType::Float,
        ),
    );

    // max(a, b) : m├¬me type
    builtins.insert(
        "max".to_string(),
        NativeFunction::new(
            max,
            vec![FieldType::Float, FieldType::Float],
            FieldType::Float,
        ),
    );

    // sqrt(nombre) : float
    builtins.insert(
        "sqrt".to_string(),
        NativeFunction::new(sqrt, vec![FieldType::Float], FieldType::Float),
    );

    // pow(base, exposant) : float
    builtins.insert(
        "pow".to_string(),
        NativeFunction::new(
            pow,
            vec![FieldType::Float, FieldType::Float],
            FieldType::Float,
        ),
    );

    // add(liste, element) : void - Ajoute un ├®l├®ment ├á une liste
    // add(map, key, value) : void - Ajoute une entr├®e dans une map
    builtins.insert(
        "add".to_string(),
        NativeFunction::new_context_aware(
            add,
            vec![
                FieldType::List(Box::new(FieldType::Integer)),
                FieldType::Integer,
            ],
            FieldType::Void,
        ),
    );

    // removeat(liste, index) : liste
    builtins.insert(
        "removeat".to_string(),
        NativeFunction::new_context_aware(
            list_removeat,
            vec![
                FieldType::List(Box::new(FieldType::Integer)),
                FieldType::Integer,
            ],
            FieldType::Void,
        ),
    );

    // range(end) : list<int> - g├®n├¿re [0, 1, ..., end-1]
    // range(start, end) : list<int> - g├®n├¿re [start, start+1, ..., end-1]
    // range(start, end, step) : list<int> - g├®n├¿re [start, start+step, ..., end-1]
    builtins.insert(
        "range".to_string(),
        NativeFunction::new(
            range,
            vec![FieldType::Integer, FieldType::Integer, FieldType::Integer],
            FieldType::Range,
        ),
    );
    // setInterval(function_name: string, interval_ms: int) : void
    // Enregistre une fonction à appeler de manière répétée
    builtins.insert(
        "setInterval".to_string(),
        NativeFunction::new_context_aware(
            set_interval,
            vec![FieldType::String, FieldType::Integer],
            FieldType::Void,
        ),
    );
    builtins
}

// Formate une valeur telle qu'affichée par print/println (chaînes entre guillemets dans les listes/maps)
fn format_value_for_print(value: &Value) -> String {
    match value {
        Value::Integer(n) => n.to_string(),
        Value::Float(f) => f.to_string(),
        Value::String(s) => s.clone(),
        Value::Boolean(b) => b.to_string(),
        Value::Template(inst) => inst.lock().unwrap().template_name.clone(),
        Value::SpawnHandle(id) => format!("<AsyncHandle({})>", id),
        Value::List(list_rc) => {
            let list = list_rc.lock().unwrap();
            let items: Vec<String> = list.iter().map(format_value_for_print_nested).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Map(map_rc) => {
            let map = map_rc.lock().unwrap();
            let items: Vec<String> = map
                .iter()
                .map(|(key, val)| {
                    let key_str = match key {
                        crate::ast::MapKey::String(s) => format!("\"{}\"", s),
                        crate::ast::MapKey::Integer(i) => i.to_string(),
                    };
                    format!("{}: {}", key_str, format_value_for_print_nested(val))
                })
                .collect();
            format!("{{{}}}", items.join(", "))
        }
        Value::Range(range) => format!("range({}, {}, {})", range.start, range.stop, range.step),
        Value::Null => String::new(),
        Value::Void => String::new(),
    }
}

// Formate un élément imbriqué (dans une liste/map) : les chaînes sont entre guillemets
fn format_value_for_print_nested(value: &Value) -> String {
    match value {
        Value::String(s) => format!("\"{}\"", s),
        Value::Integer(n) => n.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Boolean(b) => b.to_string(),
        _ => "<value>".to_string(),
    }
}

// print(valeur) - Écrit sans retour à la ligne dans ctx.output (stdout par défaut, redirigeable pour les tests)
fn print(args: &[Value], ctx: &mut Context) -> Result<Value, String> {
    if args.len() != 1 {
        return Err("print() attend 1 argument".to_string());
    }

    let text = format_value_for_print(&args[0]);
    let mut out = ctx.output.lock().unwrap();
    write!(out, "{}", text).map_err(|e| format!("Erreur d'écriture de sortie: {}", e))?;

    Ok(Value::Void)
}

// println(valeur) - Écrit avec retour à la ligne dans ctx.output (stdout par défaut, redirigeable pour les tests)
fn println_fn(args: &[Value], ctx: &mut Context) -> Result<Value, String> {
    if args.len() != 1 {
        return Err("println() attend 1 argument".to_string());
    }

    let text = format_value_for_print(&args[0]);
    let mut out = ctx.output.lock().unwrap();
    writeln!(out, "{}", text).map_err(|e| format!("Erreur d'écriture de sortie: {}", e))?;

    Ok(Value::Void)
}

// len(string) - Retourne la longueur d'une cha├«ne
fn len(args: &[Value]) -> Result<Value, String> {
    if args.len() != 1 {
        return Err("len() attend 1 argument".to_string());
    }

    match &args[0] {
        Value::String(s) => Ok(Value::Integer(s.len() as i64)),
        Value::List(list_rc) => {
            let list = list_rc.lock().unwrap();
            Ok(Value::Integer(list.len() as i64))
        }
        Value::Map(map_rc) => {
            let map = map_rc.lock().unwrap();
            Ok(Value::Integer(map.len() as i64))
        }
        Value::Range(range) => Ok(Value::Integer(range.len() as i64)),
        _ => Err("len() n├®cessite une cha├«ne, une liste, une map ou un range".to_string()),
    }
}

// get(collection, index) - Acc├¿s par index O(1)
fn get_element(args: &[Value]) -> Result<Value, String> {
    if args.len() != 2 {
        return Err("get() attend 2 arguments (collection, index)".to_string());
    }

    match (&args[0], &args[1]) {
        (Value::Range(range), Value::Integer(index)) => {
            if *index < 0 {
                return Err("get() : l'index ne peut pas ├¬tre n├®gatif".to_string());
            }
            match range.get(*index as usize) {
                Some(value) => Ok(Value::Integer(value)),
                None => Err(format!(
                    "get() : index {} hors limites pour ce range",
                    index
                )),
            }
        }
        (Value::List(list_rc), Value::Integer(index)) => {
            if *index < 0 {
                return Err("get() : l'index ne peut pas ├¬tre n├®gatif".to_string());
            }
            let list = list_rc.lock().unwrap();
            let idx = *index as usize;
            if idx >= list.len() {
                return Err(format!(
                    "get() : index {} hors limites pour une liste de taille {}",
                    index,
                    list.len()
                ));
            }
            Ok(list[idx].clone())
        }
        (Value::Range(_), _) => Err("get() : l'index doit ├¬tre un entier".to_string()),
        (Value::List(_), _) => Err("get() : l'index doit ├¬tre un entier".to_string()),
        _ => Err("get() n├®cessite un range ou une liste comme premier argument".to_string()),
    }
}

// keys(map) - Retourne la liste des cl├®s d'une map
fn map_keys(args: &[Value]) -> Result<Value, String> {
    if args.len() != 1 {
        return Err("keys() attend 1 argument".to_string());
    }

    match &args[0] {
        Value::Map(map_rc) => {
            let map = map_rc.lock().unwrap();
            let mut keys_list = Vec::new();
            for key in map.keys() {
                match key {
                    crate::ast::MapKey::String(s) => keys_list.push(Value::String(s.clone())),
                    crate::ast::MapKey::Integer(i) => keys_list.push(Value::Integer(*i)),
                }
            }
            Ok(Value::List(std::sync::Arc::new(crate::lock::Mutex::new(
                keys_list,
            ))))
        }
        _ => Err("keys() n├®cessite une map".to_string()),
    }
}

// values(map) - Retourne la liste des valeurs d'une map
fn map_values(args: &[Value]) -> Result<Value, String> {
    if args.len() != 1 {
        return Err("values() attend 1 argument".to_string());
    }

    match &args[0] {
        Value::Map(map_rc) => {
            let map = map_rc.lock().unwrap();
            let values_list: Vec<Value> = map.values().cloned().collect();
            Ok(Value::List(std::sync::Arc::new(crate::lock::Mutex::new(
                values_list,
            ))))
        }
        _ => Err("values() n├®cessite une map".to_string()),
    }
}

// str(valeur) - Convertit en cha├«ne
fn to_string(args: &[Value]) -> Result<Value, String> {
    if args.len() != 1 {
        return Err("str() attend 1 argument".to_string());
    }

    match &args[0] {
        Value::Integer(n) => Ok(Value::String(n.to_string())),
        Value::Float(f) => Ok(Value::String(f.to_string())),
        Value::String(s) => Ok(Value::String(s.clone())),
        Value::Boolean(b) => Ok(Value::String(b.to_string())),
        Value::Template(inst) => {
            let inst = inst.lock().unwrap();
            Ok(Value::String(inst.template_name.clone()))
        }
        Value::SpawnHandle(id) => Ok(Value::String(format!("<AsyncHandle({})>", id))),
        Value::List(_) => Ok(Value::String("[list]".to_string())),
        Value::Map(_) => Ok(Value::String("{map}".to_string())),
        Value::Range(range) => Ok(Value::String(format!(
            "range({}, {}, {})",
            range.start, range.stop, range.step
        ))),
        Value::Null => Ok(Value::String("null".to_string())),
        Value::Void => Ok(Value::String("void".to_string())),
    }
}

// num(string) - Convertit une cha├«ne en nombre
fn to_number(args: &[Value]) -> Result<Value, String> {
    if args.len() != 1 {
        return Err("num() attend 1 argument".to_string());
    }

    match &args[0] {
        Value::Integer(n) => Ok(Value::Integer(*n)),
        Value::Float(f) => Ok(Value::Float(*f)),
        Value::String(s) => {
            // Try parsing as integer first
            if let Ok(i) = s.parse::<i64>() {
                Ok(Value::Integer(i))
            } else {
                // If that fails, try as float
                s.parse::<f64>()
                    .map(Value::Float)
                    .map_err(|_| format!("Impossible de convertir '{}' en nombre", s))
            }
        }
        _ => Err("num() n├®cessite une cha├«ne ou un nombre".to_string()),
    }
}

// abs(nombre) - Valeur absolue
fn abs(args: &[Value]) -> Result<Value, String> {
    if args.len() != 1 {
        return Err("abs() attend 1 argument".to_string());
    }

    match &args[0] {
        Value::Integer(n) => Ok(Value::Integer(n.abs())),
        Value::Float(f) => Ok(Value::Float(f.abs())),
        _ => Err("abs() n├®cessite un nombre".to_string()),
    }
}

// min(a, b) - Minimum de deux nombres
fn min(args: &[Value]) -> Result<Value, String> {
    if args.len() != 2 {
        return Err("min() attend 2 arguments".to_string());
    }

    match (&args[0], &args[1]) {
        (Value::Integer(a), Value::Integer(b)) => Ok(Value::Integer(*a.min(b))),
        (Value::Float(a), Value::Float(b)) => Ok(Value::Float(a.min(*b))),
        (Value::Integer(a), Value::Float(b)) => Ok(Value::Float((*a as f64).min(*b))),
        (Value::Float(a), Value::Integer(b)) => Ok(Value::Float(a.min(*b as f64))),
        _ => Err("min() n├®cessite deux nombres".to_string()),
    }
}

// max(a, b) - Maximum de deux nombres
fn max(args: &[Value]) -> Result<Value, String> {
    if args.len() != 2 {
        return Err("max() attend 2 arguments".to_string());
    }

    match (&args[0], &args[1]) {
        (Value::Integer(a), Value::Integer(b)) => Ok(Value::Integer(*a.max(b))),
        (Value::Float(a), Value::Float(b)) => Ok(Value::Float(a.max(*b))),
        (Value::Integer(a), Value::Float(b)) => Ok(Value::Float((*a as f64).max(*b))),
        (Value::Float(a), Value::Integer(b)) => Ok(Value::Float(a.max(*b as f64))),
        _ => Err("max() n├®cessite deux nombres".to_string()),
    }
}

// sqrt(nombre) - Racine carr├®e
fn sqrt(args: &[Value]) -> Result<Value, String> {
    if args.len() != 1 {
        return Err("sqrt() attend 1 argument".to_string());
    }

    match &args[0] {
        Value::Integer(n) => {
            if *n < 0 {
                Err("sqrt() ne peut pas calculer la racine d'un nombre n├®gatif".to_string())
            } else {
                Ok(Value::Float((*n as f64).sqrt()))
            }
        }
        Value::Float(f) => {
            if *f < 0.0 {
                Err("sqrt() ne peut pas calculer la racine d'un nombre n├®gatif".to_string())
            } else {
                Ok(Value::Float(f.sqrt()))
            }
        }
        _ => Err("sqrt() n├®cessite un nombre".to_string()),
    }
}

// pow(base, exposant) - Puissance
fn pow(args: &[Value]) -> Result<Value, String> {
    if args.len() != 2 {
        return Err("pow() attend 2 arguments".to_string());
    }

    match (&args[0], &args[1]) {
        (Value::Integer(base), Value::Integer(exp)) => {
            // If exponent is non-negative, return integer
            if *exp >= 0 {
                Ok(Value::Integer(base.pow(*exp as u32)))
            } else {
                // Negative exponent requires float
                Ok(Value::Float((*base as f64).powf(*exp as f64)))
            }
        }
        (Value::Float(base), Value::Float(exp)) => Ok(Value::Float(base.powf(*exp))),
        (Value::Integer(base), Value::Float(exp)) => Ok(Value::Float((*base as f64).powf(*exp))),
        (Value::Float(base), Value::Integer(exp)) => Ok(Value::Float(base.powf(*exp as f64))),
        _ => Err("pow() n├®cessite deux nombres".to_string()),
    }
}

// add(liste, element) ou add(map, key, value) - Ajoute un ├®l├®ment ├á une liste ou une entr├®e dans une map
fn add(args: &[Value], ctx: &mut Context) -> Result<Value, String> {
    match args.len() {
        2 => {
            // add(liste, element)
            match &args[0] {
                Value::List(list_rc) => {
                    list_rc.lock().unwrap().push(args[1].clone());
                    ctx.refresh_alarm_catalog(&args[0]);
                    Ok(Value::Void)
                }
                _ => Err(
                    "add() avec 2 arguments n├®cessite une liste comme premier argument"
                        .to_string(),
                ),
            }
        }
        3 => {
            // add(map, key, value)
            match &args[0] {
                Value::Map(map_rc) => {
                    let key_value = &args[1];
                    let value = args[2].clone();

                    // Convertir Value en MapKey
                    let map_key = match key_value {
                        Value::String(s) => crate::ast::MapKey::String(s.clone()),
                        Value::Integer(i) => crate::ast::MapKey::Integer(*i),
                        _ => {
                            return Err(
                                "add() n├®cessite une cl├® de type string ou int".to_string()
                            )
                        }
                    };

                    map_rc.lock().unwrap().insert(map_key, value);
                    ctx.refresh_alarm_catalog(&args[0]);
                    Ok(Value::Void)
                }
                _ => Err(
                    "add() avec 3 arguments n├®cessite une map comme premier argument".to_string(),
                ),
            }
        }
        _ => Err(
            "add() attend 2 arguments (liste, element) ou 3 arguments (map, key, value)"
                .to_string(),
        ),
    }
}

// removeat(liste, index) - Supprime l'├®l├®ment ├á l'indice donn├® et retourne la liste modifi├®e
fn list_removeat(args: &[Value], ctx: &mut Context) -> Result<Value, String> {
    if args.len() != 2 {
        return Err("removeat() attend 2 arguments (liste, index)".to_string());
    }

    match (&args[0], &args[1]) {
        (Value::List(list_rc), Value::Integer(index)) => {
            let idx = *index as usize;
            let mut list = list_rc.lock().unwrap();
            if idx >= list.len() {
                return Err(format!(
                    "Index {} hors limites pour une liste de taille {}",
                    idx,
                    list.len()
                ));
            }
            list.remove(idx);
            drop(list);
            ctx.refresh_alarm_catalog(&args[0]);
            Ok(args[0].clone())
        }
        (Value::List(_), _) => Err("removeat() n├®cessite un entier comme index".to_string()),
        _ => Err("removeat() n├®cessite une liste comme premier argument".to_string()),
    }
}

// range(end) ou range(start, end) ou range(start, end, step)
// G├®n├¿re un objet Range it├®rable comme en Python (O(1) en m├®moire)
fn range(args: &[Value]) -> Result<Value, String> {
    let (start, end, step) = match args.len() {
        1 => {
            // range(end) -> [0, 1, ..., end-1]
            match &args[0] {
                Value::Integer(n) => (0, *n, 1),
                _ => return Err("range() n├®cessite des entiers".to_string()),
            }
        }
        2 => {
            // range(start, end) -> [start, start+1, ..., end-1]
            match (&args[0], &args[1]) {
                (Value::Integer(s), Value::Integer(e)) => (*s, *e, 1),
                _ => return Err("range() n├®cessite des entiers".to_string()),
            }
        }
        3 => {
            // range(start, end, step) -> [start, start+step, ..., end-1]
            match (&args[0], &args[1], &args[2]) {
                (Value::Integer(s), Value::Integer(e), Value::Integer(st)) => {
                    if *st == 0 {
                        return Err("range() step ne peut pas ├¬tre 0".to_string());
                    }
                    (*s, *e, *st)
                }
                _ => return Err("range() n├®cessite des entiers".to_string()),
            }
        }
        _ => return Err("range() attend 1, 2 ou 3 arguments".to_string()),
    };

    Ok(Value::Range(crate::ast::RangeIterator::new(
        start, end, step,
    )))
}

// setInterval(function_name: string, interval_ms: int) : void
// Enregistre une fonction à appeler de manière répétée
fn set_interval(args: &[Value], ctx: &mut Context) -> Result<Value, String> {
    if args.len() != 2 {
        return Err(format!(
            "setInterval attend 2 arguments (function_name: string, interval_ms: int), {} fourni(s)",
            args.len()
        ));
    }

    // Extraire le nom de la fonction
    let function_name = match &args[0] {
        Value::String(s) => s.clone(),
        _ => {
            return Err(
                "setInterval: le premier argument doit être une string (nom de la fonction)"
                    .to_string(),
            )
        }
    };

    // Extraire l'intervalle en ms
    let interval_ms = match &args[1] {
        Value::Integer(i) => *i as u64,
        _ => {
            return Err(
                "setInterval: le second argument doit être un int (intervalle en ms)".to_string(),
            )
        }
    };

    // Vérifier que la fonction existe
    if !ctx.functions.contains_key(&function_name) {
        return Err(format!(
            "setInterval: la fonction '{}' n'existe pas",
            function_name
        ));
    }

    // Enregistrer l'intervalle
    ctx.intervals
        .lock()
        .unwrap()
        .push((function_name.clone(), interval_ms));

    Ok(Value::Void)
}
