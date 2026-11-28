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

class ShapeGeometry {
    static bounds(left, top, right, bottom) {
        return { x: left, y: top, left, top, right, bottom,
            width: right - left, height: bottom - top,
            centerX: (left + right) / 2, centerY: (top + bottom) / 2 };
    }

    static getShapeBounds(shape, getSymbolBounds = () => null) {
        if (shape.type === 'symbol') {
            return getSymbolBounds(shape) || this.bounds(shape.x, shape.y, shape.x + shape.width, shape.y + shape.height);
        }
        if (shape.type === 'group') {
            const children = (shape.shapes || []).map(child => this.getShapeBounds(child, getSymbolBounds));
            return children.length ? this.bounds(Math.min(...children.map(child => child.left)),
                Math.min(...children.map(child => child.top)), Math.max(...children.map(child => child.right)),
                Math.max(...children.map(child => child.bottom))) : this.bounds(0, 0, 0, 0);
        }
        if (['rectangle', 'button', 'image'].includes(shape.type)) {
            return this.bounds(shape.x, shape.y, shape.x + shape.width, shape.y + shape.height);
        }
        if (shape.type === 'ellipse') {
            return this.bounds(shape.cx - shape.rx, shape.cy - shape.ry, shape.cx + shape.rx, shape.cy + shape.ry);
        }
        if (shape.type === 'text') {
            if (typeof document !== 'undefined' && document.body) {
                const namespace = 'http://www.w3.org/2000/svg';
                const svg = document.createElementNS(namespace, 'svg');
                const text = document.createElementNS(namespace, 'text');
                svg.style.cssText = 'position:absolute;visibility:hidden;pointer-events:none;width:0;height:0';
                for (const [attribute, value] of Object.entries({ x: shape.x, y: shape.y,
                    'font-size': shape.fontSize, 'font-family': shape.fontFamily,
                    'font-weight': shape.fontWeight, 'font-style': shape.fontStyle, 'text-anchor': shape.textAnchor })) {
                    if (value !== undefined) text.setAttribute(attribute, value);
                }
                text.textContent = String(shape.text ?? '');
                svg.appendChild(text);
                document.body.appendChild(svg);
                try {
                    const bounds = text.getBBox();
                    return this.bounds(bounds.x, bounds.y, bounds.x + bounds.width, bounds.y + bounds.height);
                } finally {
                    svg.remove();
                }
            }
            const width = String(shape.text ?? '').length * shape.fontSize * 0.6;
            const offset = shape.textAnchor === 'end' ? width : shape.textAnchor === 'middle' ? width / 2 : 0;
            return this.bounds(shape.x - offset, shape.y - shape.fontSize,
                shape.x - offset + width, shape.y + shape.fontSize * 0.2);
        }
        if (shape.type === 'checkbox') {
            const width = shape.width + shape.labelOffset + shape.label.length * shape.fontSize * 0.6;
            return this.bounds(shape.x, shape.y, shape.x + width, shape.y + shape.height);
        }
        if (shape.type === 'line') {
            return this.bounds(Math.min(shape.x1, shape.x2), Math.min(shape.y1, shape.y2),
                Math.max(shape.x1, shape.x2), Math.max(shape.y1, shape.y2));
        }
        if (shape.type === 'polygon' && shape.points?.length) {
            return this.bounds(Math.min(...shape.points.map(point => point.x)), Math.min(...shape.points.map(point => point.y)),
                Math.max(...shape.points.map(point => point.x)), Math.max(...shape.points.map(point => point.y)));
        }
        if (shape.type === 'arc') {
            const bounds = this.getArcBounds(shape);
            return this.bounds(bounds.x, bounds.y, bounds.x + bounds.width, bounds.y + bounds.height);
        }
        return this.bounds(0, 0, 0, 0);
    }

    static getArcBounds(shape) {
        const start = (shape.startAngle || 0) * Math.PI / 180;
        let end = (shape.endAngle ?? 90) * Math.PI / 180;
        if (end < start) end += 2 * Math.PI;
        const angles = [start, end];
        for (let quadrant = Math.ceil(start / (Math.PI / 2)); quadrant * Math.PI / 2 <= end; quadrant++) {
            angles.push(quadrant * Math.PI / 2);
        }
        const xs = angles.map(angle => shape.cx + shape.r * Math.cos(angle));
        const ys = angles.map(angle => shape.cy + shape.r * Math.sin(angle));
        const bounds = this.bounds(Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys));
        return { x: bounds.x, y: bounds.y, width: bounds.width, height: bounds.height };
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = ShapeGeometry;
if (typeof window !== 'undefined') window.ShapeGeometry = ShapeGeometry;