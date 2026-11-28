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
(function (root) {
    'use strict';

    /** Patches only the edited source range; unrelated comments and alarms stay intact.
     * All offsets use UTF-16, shared by the API, JavaScript and Monaco. */
    class TemplateDocument {
        constructor(code, description, onEdit) {
            this.code = code;
            this.description = description;
            this.onEdit = onEdit;
            this.ranges = [description.header_range, description.insert_range,
                ...description.fields.map(field => field.range),
                ...(description.alarms || []).map(alarm => alarm.range),
                ...description.methods.flatMap(method => [method.range, method.signature_range, method.body_range])];
        }

        replace(target, text) {
            text = this.normalize(text);
            const { start, end } = target;
            const delta = text.length - (end - start);
            if (this.code.slice(start, end) === text) return;
            this.code = this.code.slice(0, start) + text + this.code.slice(end);
            for (const range of this.ranges) {
                if (range === target) range.end = start + text.length;
                else if (range.start >= end) { range.start += delta; range.end += delta; }
                else if (range.end > start) range.end += delta;
            }
            this.onEdit?.(start, end, text);
        }

        normalize(text) {
            return text.replace(/\r\n|\r|\n/g, this.code.includes('\r\n') ? '\r\n' : '\n');
        }

        insertMember(declaration, before) {
            const { header_range, insert_range, fields, methods, alarms = [] } = this.description;
            const lineStart = offset => this.code.lastIndexOf('\n', offset - 1) + 1;
            const indentationAt = offset => this.code.slice(lineStart(offset), offset).match(/^[\t ]*$/)?.[0];
            const closingIndent = indentationAt(insert_range.start);
            const outerIndent = closingIndent ?? indentationAt(header_range.start) ?? '';
            const memberIndent = [...fields, ...methods, ...alarms]
                .map(member => indentationAt(member.range.start))
                .find(indent => indent?.startsWith(outerIndent) && indent.length > outerIndent.length)
                ?? outerIndent + '    ';
            const beforeIndent = before && indentationAt(before.start);
            const insertion = beforeIndent === undefined || !before ? insert_range.start : before.start;
            const inline = insertion === insert_range.start && closingIndent === undefined;
            const start = inline ? insertion : lineStart(insertion);
            const code = declaration.split('\n').map(line => line ? memberIndent + line : '').join('\n');
            const text = inline ? `\n${code}\n${outerIndent}` : `${code}\n`;
            return { range: { start, end: start }, text };
        }

        removeMember(range) {
            const start = this.code.lastIndexOf('\n', range.start - 1) + 1;
            const lineBreak = this.code.indexOf('\n', range.end);
            const end = lineBreak < 0 ? this.code.length : lineBreak;
            if (/^[\t ]*$/.test(this.code.slice(start, range.start))
                && /^[\t ]*\r?$/.test(this.code.slice(range.end, end))) {
                return { start, end: lineBreak < 0 ? end : end + 1 };
            }
            return range;
        }

        formatMethodBody(method, rawBody, offset = rawBody.length) {
            const body = this.normalize(rawBody);
            const cursor = this.normalize(rawBody.slice(0, offset)).length;
            const separator = body.includes('\r\n') || this.code.includes('\r\n') ? '\r\n' : '\n';
            const lineStart = this.code.lastIndexOf('\n', method.range.start - 1) + 1;
            const indent = this.code.slice(lineStart, method.range.start).match(/^[\t ]*/)[0];
            const unit = indent.includes('\t') ? '\t' : '    ';
            const required = indent + unit;
            const edits = [];
            const lines = body.split(separator);
            const protectedStarts = [...body.matchAll(/\/\/[^\r\n]*|\/\*[\s\S]*?(?:\*\/|$)|"(?:\\[\s\S]|[^"\\])*(?:"|$)/g)]
                .filter(match => !match[0].startsWith('//'));
            const isContinuation = start => protectedStarts.some(match => match.index < start && start < match.index + match[0].length);
            let start = 0;
            for (let index = 0; index < lines.length; index++) {
                const line = lines[index];
                if (line.trim() && !isContinuation(start)) {
                    const leading = line.match(/^[\t ]*/)[0];
                    const missing = required.startsWith(leading) ? required.slice(leading.length) : '';
                    const newline = index === 0 ? separator : '';
                    if (missing || newline) edits.push({ start, end: start, text: newline + missing });
                }
                start += line.length + separator.length;
            }
            const lastLine = lines.at(-1);
            const lastStart = body.length - lastLine.length;
            if (!isContinuation(body.length)) {
                if (lastLine.trim()) {
                    edits.push({ start: body.length, end: body.length, text: separator + indent });
                } else if (lines.length > 1) {
                    edits.push({ start: lastStart, end: body.length, text: indent });
                } else {
                    edits.push({ start: 0, end: body.length, text: separator + indent });
                }
            }
            let mappedOffset = cursor;
            let text = body;
            for (const edit of edits.reverse()) {
                text = text.slice(0, edit.start) + edit.text + text.slice(edit.end);
                if (cursor >= edit.start && edit.start !== body.length) {
                    mappedOffset += edit.text.length - (Math.min(cursor, edit.end) - edit.start);
                }
            }
            return { text, offset: mappedOffset };
        }

        static initializerCompletion(text, cursor) {
            const opening = text.search(/\S/);
            if (text[opening] !== '{' || cursor <= opening) return null;

            const provided = new Set();
            let depth = 1;
            let segmentStart = opening + 1;
            let current;
            const completeSegment = end => {
                const segment = text.slice(segmentStart, end);
                const key = /^\s*(\w+)\s*:/.exec(segment);
                if (key) provided.add(key[1]);
                if (segmentStart <= cursor && cursor <= end) current = { segment, start: segmentStart, key };
            };
            const tokens = /"(?:\\[\s\S]|[^"\\])*(?:"|$)|\/\/[^\r\n]*|\/\*[\s\S]*?(?:\*\/|$)|[{}[\](),]/g;
            tokens.lastIndex = segmentStart;
            for (let token; (token = tokens.exec(text));) {
                if (token[0].length !== 1) continue;
                if ('{[('.includes(token[0])) depth++;
                if ('}])'.includes(token[0])) depth--;
                if ((depth === 1 && token[0] === ',') || depth === 0) {
                    completeSegment(token.index);
                    segmentStart = token.index + 1;
                    if (depth === 0) break;
                }
            }
            if (depth > 0) completeSegment(text.length);
            if (!current) return null;

            const prefix = text.slice(current.start, cursor);
            const match = /^(\s*)(\w*)$/.exec(prefix);
            if (!match) return null;
            const start = current.start + match[1].length;
            const end = cursor + (/^\w*/.exec(text.slice(cursor))[0].length);
            const hasColon = /^\s*:/.test(text.slice(end));
            if (current.key) provided.delete(current.key[1]);
            return { start, end, prefix: match[2].toLowerCase(), hasColon, provided };
        }

        updateField(field) {
            const flags = `${field.published ? 'published ' : ''}${field.historized ? field.historized + ' ' : ''}`;
            const value = field.default_value.trim();
            const separator = field.block_initializer && value.startsWith('{') ? ' ' : ' = ';
            this.replace(field.range, `attribute ${flags}${field.name}: ${field.field_type}${value ? separator + value : ''};`);
        }

        updateParent(parent) {
            this.description.parent = parent || null;
            this.replace(this.description.header_range,
                `template ${this.description.name}${parent ? ` extends ${parent}` : ''} `);
        }
    }

    root.TemplateDocument = TemplateDocument;
    if (typeof module !== 'undefined' && module.exports) module.exports = TemplateDocument;
})(typeof window === 'undefined' ? globalThis : window);
