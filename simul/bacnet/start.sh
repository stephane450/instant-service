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

simulator_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
venv_python="$simulator_dir/.venv/bin/python"

# Le simulateur dispose de sa propre installation Python.
if [ ! -x "$venv_python" ]; then
    python3 -m venv "$simulator_dir/.venv"
fi
"$venv_python" -m pip --disable-pip-version-check install -r "$simulator_dir/requirements.txt"

exec "$venv_python" "$simulator_dir/scheduler.py" "$@"
