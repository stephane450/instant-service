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

class DesignerRubberBand {
    constructor(designer, eventDocument = document, eventWindow = window) {
        this.designer = designer;
        this.eventDocument = eventDocument;
        this.eventWindow = eventWindow;
        this.move = event => {
            if (event.buttons === 0) designer.endRubberBand();
            else designer.updateRubberBand(designer.getMousePoint(event));
        };
        this.up = event => {
            if (event.button !== 0) return;
            designer.updateRubberBand(designer.getMousePoint(event));
            designer.endRubberBand();
        };
        this.cancel = () => designer.endRubberBand(false);
        this.keydown = event => {
            if (event.key === 'Escape') this.cancel();
        };
        eventDocument.addEventListener('mousemove', this.move);
        eventDocument.addEventListener('mouseup', this.up);
        eventDocument.addEventListener('keydown', this.keydown);
        eventWindow.addEventListener('blur', this.cancel);
    }

    dispose() {
        this.eventDocument.removeEventListener('mousemove', this.move);
        this.eventDocument.removeEventListener('mouseup', this.up);
        this.eventDocument.removeEventListener('keydown', this.keydown);
        this.eventWindow.removeEventListener('blur', this.cancel);
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = DesignerRubberBand;
else window.DesignerRubberBand = DesignerRubberBand;