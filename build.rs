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

use std::{env, fs, path::PathBuf};

fn main() {
    lalrpop::process_root().unwrap();
    build_language_reference();
}

/// Assemble tous les chapitres IS, y compris ceux ajoutés après la première version.
fn build_language_reference() {
    let directory = PathBuf::from("docs/language");
    println!("cargo:rerun-if-changed={}", directory.display());
    // Le guide de l'agent figure séparément en tête du prompt.
    let mut chapters: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file() && path.file_name().unwrap() != "AI_REFERENCE.md")
        .collect();
    chapters.sort();
    let mut reference = String::new();
    for path in chapters {
        println!("cargo:rerun-if-changed={}", path.display());
        reference.push_str(&format!(
            "\n\n## {}\n\n",
            path.file_name().unwrap().to_string_lossy()
        ));
        reference.push_str(&fs::read_to_string(path).unwrap());
    }
    let destination = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("is-reference.md");
    fs::write(destination, reference).unwrap();
}
