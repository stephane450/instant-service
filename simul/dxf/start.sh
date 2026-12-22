#!/bin/sh
# Copyright 2025 Stéphane Berruer
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.
#

set -eu

case "$0" in
    */*) script_parent=${0%/*} ;;
    *) script_parent=. ;;
esac
simulator_dir=$(CDPATH= cd -- "${script_parent:-/}" && pwd)
venv="$simulator_dir/.venv"

# Utiliser le Python de l'environnement local, y compris depuis Git Bash sous Windows.
if [ ! -x "$venv/bin/python" ] && [ ! -x "$venv/Scripts/python.exe" ]; then
    if command -v python3 >/dev/null 2>&1; then
        python3 -m venv "$venv"
    else
        python -m venv "$venv"
    fi
fi
venv_python="$venv/bin/python"
if [ ! -x "$venv_python" ]; then
    venv_python="$venv/Scripts/python.exe"
fi

"$venv_python" -m pip --disable-pip-version-check install -r "$simulator_dir/requirements.txt"
exec "$venv_python" -X utf8 -B "$simulator_dir/generate.py" "$@"
