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

const DesignerShapeGeometry = typeof module !== 'undefined' && module.exports
    ? require('../shape-geometry.js') : window.ShapeGeometry;

class DesignerGeometry {
    static isValidPolygon(points) {
        if (!Array.isArray(points) || points.length < 3 ||
            points.some(point => !Number.isFinite(point.x) || !Number.isFinite(point.y))) return false;
        const tolerance = 1e-8;
        const cross = (first, second, third) =>
            (second.x - first.x) * (third.y - first.y) - (second.y - first.y) * (third.x - first.x);
        const onSegment = (first, second, point) => Math.abs(cross(first, second, point)) <= tolerance &&
            point.x >= Math.min(first.x, second.x) - tolerance && point.x <= Math.max(first.x, second.x) + tolerance &&
            point.y >= Math.min(first.y, second.y) - tolerance && point.y <= Math.max(first.y, second.y) + tolerance;
        let area = 0;
        for (let index = 0; index < points.length; index++) {
            const first = points[index];
            const second = points[(index + 1) % points.length];
            const third = points[(index + 2) % points.length];
            area += cross(points[0], first, second);
            if (onSegment(first, second, third) || onSegment(second, third, first)) return false;
            for (let other = index + 1; other < points.length; other++) {
                if (Math.hypot(first.x - points[other].x, first.y - points[other].y) <= tolerance) return false;
                if (other === index + 1 || (index === 0 && other === points.length - 1)) continue;
                const start = points[other];
                const end = points[(other + 1) % points.length];
                if (onSegment(first, second, start) || onSegment(first, second, end) ||
                    onSegment(start, end, first) || onSegment(start, end, second) ||
                    (cross(first, second, start) * cross(first, second, end) < 0 &&
                        cross(start, end, first) * cross(start, end, second) < 0)) return false;
            }
        }
        return Math.abs(area) > tolerance;
    }

    static getShapeBounds(shape, getSymbolBounds = () => null) {
        return DesignerShapeGeometry.getShapeBounds(shape, getSymbolBounds);
    }

    static getArcBounds(shape) {
        const centerX = shape.cx;
        const centerY = shape.cy;
        const radius = shape.r;
        const startAngle = (shape.startAngle || 0) * Math.PI / 180;
        const endAngle = (shape.endAngle || 90) * Math.PI / 180;
        const startX = centerX + radius * Math.cos(startAngle);
        const startY = centerY + radius * Math.sin(startAngle);
        const endX = centerX + radius * Math.cos(endAngle);
        const endY = centerY + radius * Math.sin(endAngle);
        let minX = Math.min(startX, endX);
        let maxX = Math.max(startX, endX);
        let minY = Math.min(startY, endY);
        let maxY = Math.max(startY, endY);
        let endAngleNormalized = endAngle;
        if (endAngleNormalized < startAngle) endAngleNormalized += 2 * Math.PI;
        const cardinals = [0, Math.PI / 2, Math.PI, 3 * Math.PI / 2, 2 * Math.PI];
        for (const cardinal of cardinals) {
            if (startAngle <= cardinal && cardinal <= endAngleNormalized) {
                const pointX = centerX + radius * Math.cos(cardinal);
                const pointY = centerY + radius * Math.sin(cardinal);
                minX = Math.min(minX, pointX);
                maxX = Math.max(maxX, pointX);
                minY = Math.min(minY, pointY);
                maxY = Math.max(maxY, pointY);
            }
        }
        return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
    }

    static getPolygonBounds(shape) {
        if (shape.points.length === 0) return { x: 0, y: 0, width: 0, height: 0 };
        let minX = shape.points[0].x, maxX = shape.points[0].x;
        let minY = shape.points[0].y, maxY = shape.points[0].y;
        for (const point of shape.points) {
            minX = Math.min(minX, point.x);
            maxX = Math.max(maxX, point.x);
            minY = Math.min(minY, point.y);
            maxY = Math.max(maxY, point.y);
        }
        return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = DesignerGeometry;
if (typeof window !== 'undefined') window.DesignerGeometry = DesignerGeometry;