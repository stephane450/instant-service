// Définition du langage Instant Service pour Monaco Editor

// Configuration de Monaco
require.config({ paths: { vs: '/editor/monaco-editor/min/vs' } });

require(['vs/editor/editor.main'], function () {
    // Enregistrement du langage Instant Service
    monaco.languages.register({ id: 'instantservice' });

    // Configuration des brackets pour le matching
    monaco.languages.setLanguageConfiguration('instantservice', {
        brackets: [
            ['{', '}'],
            ['[', ']'],
            ['(', ')']
        ],
        autoClosingPairs: [
            { open: '{', close: '}' },
            { open: '[', close: ']' },
            { open: '(', close: ')' },
            { open: '"', close: '"' },
            { open: "'", close: "'" }
        ],
        surroundingPairs: [
            { open: '{', close: '}' },
            { open: '[', close: ']' },
            { open: '(', close: ')' },
            { open: '"', close: '"' },
            { open: "'", close: "'" }
        ]
    });

    // Configuration de la tokenization (coloration syntaxique)
    monaco.languages.setMonarchTokensProvider('instantservice', {
        keywords: [
            'template', 'extends', 'attribute', 'published', 'historized',
            'function', 'return', 'var', 'if', 'else', 'while', 'foreach', 'in',
            'new', 'null', 'true', 'false', 'alarm', 'when', 'global', 'spawn', 'join',
            'locked'
        ],
        typeKeywords: [
            'int', 'float', 'string', 'bool', 'void', 'list', 'map'
        ],
        operators: [
            '=', '>', '<', '!', '==', '<=', '>=', '!=',
            '+', '-', '*', '/', '&&', '||'
        ],
        symbols: /[=><!~?:&|+\-*\/\^%]+/,
        escapes: /\\(?:[abfnrtv\\"']|x[0-9A-Fa-f]{1,4}|u[0-9A-Fa-f]{4}|U[0-9A-Fa-f]{8})/,

        tokenizer: {
            root: [
                // Identifiants et mots-clés
                [/[a-z_$][\w$]*/, {
                    cases: {
                        '@typeKeywords': 'keyword.type',
                        '@keywords': 'keyword',
                        '@default': 'identifier'
                    }
                }],
                [/[A-Z][\w\$]*/, 'type.identifier'],

                // Espaces blancs
                { include: '@whitespace' },

                // Délimiteurs et opérateurs
                [/[{}()\[\]]/, '@brackets'],
                [/[<>](?!@symbols)/, '@brackets'],
                [/@symbols/, {
                    cases: {
                        '@operators': 'operator',
                        '@default': ''
                    }
                }],

                // Nombres
                [/\d*\.\d+([eE][\-+]?\d+)?/, 'number.float'],
                [/\d+/, 'number'],

                // Délimiteurs
                [/[;,.]/, 'delimiter'],

                // Chaînes de caractères
                [/"([^"\\]|\\.)*$/, 'string.invalid'],
                [/"/, 'string', '@string'],

                // Commentaires
                [/\/\/.*$/, 'comment'],
            ],

            whitespace: [
                [/[ \t\r\n]+/, 'white'],
                [/\/\/.*$/, 'comment'],
            ],

            string: [
                [/[^\\"]+/, 'string'],
                [/@escapes/, 'string.escape'],
                [/\\./, 'string.escape.invalid'],
                [/"/, 'string', '@pop']
            ],
        },
    });

    // Parser pour extraire les définitions du code
    function endOfBlock(code, start) {
        let depth = 0;
        for (let index = start; index < code.length; index++) {
            if (code[index] === '{') depth++;
            if (code[index] === '}' && --depth === 0) return index;
        }
        return code.length;
    }

    function parseCodeDefinitions(code) {
        const definitions = {
            functions: [],
            templates: [],
            variables: [],
            ignored: []
        };
        code = code.replace(/"(?:\\.|[^"\\])*"|\/\/[^\r\n]*|\/\*[\s\S]*?\*\//g, (token, offset) => {
            definitions.ignored.push({ start: offset, end: offset + token.length });
            return token.replace(/[^\r\n]/g, " ");
        });

        definitions.maskedSource = code;

        try {
            const functionHeader = /\bfunction\s+(\w+)\s*\(([^)]*)\)\s*(?::\s*([^{};]+?)\s*)?\{/g;
            const parameters = text => text.trim() ? text.split(/,\s*(?=\w+\s*:)/).flatMap(parameter => {
                const separator = parameter.indexOf(':');
                if (separator < 0) return [];
                return [{ name: parameter.slice(0, separator).trim(), type: parameter.slice(separator + 1).trim() }];
            }) : [];
            let match;

            // Parser les variables (var declarations)
            const varRegex = /var\s+(\w+)\s*=/g;
            while ((match = varRegex.exec(code)) !== null) {
                definitions.variables.push(match[1]);
            }

            // Parser les templates
            const templateRegex = /template\s+(\w+)(?:\s+extends\s+(\w+))?\s*\{/g;
            while ((match = templateRegex.exec(code)) !== null) {
                const [, name, parent] = match;
                const startBrace = templateRegex.lastIndex - 1;
                const endBrace = endOfBlock(code, startBrace);
                templateRegex.lastIndex = endBrace + 1;

                const body = code.substring(startBrace + 1, endBrace);
                const fields = [];
                const methods = [];
                const alarms = Array.from(body.matchAll(/(?:^|[;{}])\s*alarm\s+(\w+)/g), match => match[1]);
                
                // Extraire les attributs
                const attrRegex = /attribute(?:\s+published)?(?:\s+historized(?:\([^)]*\))?)?\s+(\w+)\s*:\s*(\w+(?:<[^>]+>)?)/g;
                let attrMatch;
                while ((attrMatch = attrRegex.exec(body)) !== null) {
                    fields.push({ name: attrMatch[1], type: attrMatch[2] });
                }
                
                // Extraire les méthodes
                const methodRegex = new RegExp(functionHeader);
                let methodMatch;
                while ((methodMatch = methodRegex.exec(body)) !== null) {
                    const [, methodName, params, returnType] = methodMatch;
                    const start = startBrace + methodRegex.lastIndex;
                    const end = endOfBlock(code, start);
                    methodRegex.lastIndex = end - startBrace;
                    methods.push({ name: methodName, params: parameters(params), returnType: returnType || 'void', start, end });
                }

                definitions.templates.push({ name, parent, fields, methods, start: startBrace, end: endBrace, alarms });
            }

            while ((match = functionHeader.exec(code)) !== null) {
                if (definitions.templates.some(template => match.index > template.start && match.index < template.end)) continue;
                const [, name, params, returnType] = match;
                definitions.functions.push({ name, params: parameters(params), returnType: returnType || 'void' });
            }
        } catch (e) {
            console.error('Erreur lors du parsing:', e);
        }

        return definitions;
    }

    // Configuration de l'autocomplétion
    function historyCompletion(source, offset) {
        const before = source.slice(0, offset);
        const after = source.slice(offset);
        const declaration = /\battribute\s+(?:published\s+)?(\w*)$/.exec(before);
        if (declaration && 'historized'.startsWith(declaration[1])) {
            return { prefix: declaration[1], choices: [['historized', 'historized', 'Historisation sur changement']] };
        }

        const history = /\battribute\s+(?:published\s+)?historized\s*\(([^()]*)$/.exec(before);
        if (!history) return null;
        const options = history[1].trimStart();
        const result = (prefix, choices) => ({ prefix, choices: choices.filter(([label]) => label.startsWith(prefix)) });

        if (/^\w*$/.test(options)) {
            return result(options, [
                ['change', /^\s*,/.test(after) ? 'change' : 'change, ', 'Enregistrer au-delà d’un seuil'],
                ['every', 'every ', 'Enregistrer selon un intervalle'],
            ]);
        }

        const unit = /^every\s+\d+\s*(\w*)$/.exec(options);
        if (unit) {
            return result(unit[1], [['s', 's', 'Secondes'], ['ms', 'ms', 'Millisecondes']]);
        }

        const connector = /^every\s+\d+\s*(?:ms|s)\s+(\w*)$/.exec(options);
        if (connector) {
            return result(connector[1], [['or', 'or ', 'Ajouter un seuil au mode périodique']]);
        }

        const hybrid = /^every\s+\d+\s*(?:ms|s)\s+or\s+(\w*)$/.exec(options);
        if (hybrid) {
            return result(hybrid[1], [['change', 'change ', 'Enregistrer aussi sur dépassement du seuil']]);
        }

        const threshold = /^(?:change\s*,|every\s+\d+\s*(?:ms|s)\s+or\s+change\s+)\s*\d+(?:\.\d+)?\s*$/;
        if (threshold.test(options) && !/^[\d.%]/.test(after)) {
            return result('', [['%', '%', 'Seuil relatif en pourcentage']]);
        }

        return result('', []);
    }

    function findInitializer(source, offset) {
        const blocks = [];
        const openings = /(?:\b(global)\s+\w+\s*|\battribute\s+(?:published\s+)?(?:historized(?:\([^)]*\))?\s+)?\w+\s*:\s*(\w+)\s*|\bnew\s+(\w+)\s*|\b\w+\s*:\s*(\w+)\s*)?\{|}/g;
        for (let match; (match = openings.exec(source)) && match.index < offset;) {
            const brace = openings.lastIndex - 1;
            if (brace >= offset) break;
            if (match[0] === '}') {
                blocks.pop();
                continue;
            }
            const [, global, attributeType, newType, instanceType] = match;
            const type = attributeType || newType || (blocks.at(-1)?.global ? instanceType : null);
            blocks.push({ global: Boolean(global), type, brace });
        }
        return blocks.at(-1);
    }

    const modelContexts = new WeakMap();
    window.setInstantServiceCompletionContext = (model, source) => modelContexts.set(model, source);

    monaco.languages.registerCompletionItemProvider('instantservice', {
        triggerCharacters: ['.', '{', ',', '(', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ' '],
        provideCompletionItems: async (model, position, completion) => {
            const word = model.getWordUntilPosition(position);
            const range = {
                startLineNumber: position.lineNumber,
                endLineNumber: position.lineNumber,
                startColumn: word.startColumn,
                endColumn: word.endColumn
            };

            const code = model.getValue();
            const modelOffset = model.getOffsetAt(position);
            const surrounding = modelContexts.get(model)?.(modelOffset);
            const source = surrounding?.source ?? code;
            const offset = surrounding?.offset ?? modelOffset;
            const historyTrigger = /^[ (0-9]$/.test(completion?.triggerCharacter || '');
            if (historyTrigger && !historyCompletion(source, offset)?.choices.length) {
                return { suggestions: [] };
            }
            const definitions = parseCodeDefinitions(source);
            if (definitions.ignored.some(range => range.start < offset && offset <= range.end)) {
                return { suggestions: [] };
            }
            const history = historyCompletion(definitions.maskedSource, offset);
            if (history) {
                const suffix = /^[a-zA-Z_]\w*/.exec(definitions.maskedSource.slice(offset))?.[0] || '';
                return { suggestions: history.choices.map(([label, insertText, detail]) => ({
                    label,
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText,
                    detail,
                    filterText: history.prefix || label,
                    range: {
                        ...range,
                        startColumn: position.column - history.prefix.length,
                        endColumn: position.column + suffix.length,
                    },
                })) };
            }
            if (historyTrigger) {
                return { suggestions: [] };
            }
            const owner = definitions.templates.find(template => template.methods.some(method =>
                method.start < offset && offset <= method.end));
            const activeMethod = owner?.methods.find(method => method.start < offset && offset <= method.end);

            // Détecter le contexte (après un point pour accès membre)
            const lineContent = model.getLineContent(position.lineNumber);
            const textBeforeCursor = lineContent.substring(0, position.column - 1);
            const dotMatch = textBeforeCursor.match(/(\w+(?:\.\w+)*)\.(\w*)$/);
            const afterDot = !!dotMatch;
            
            const suggestions = [];
            const templates = {
                ...(window.InstantServiceBuiltins?.templates?.() || {}),
                ...Object.fromEntries(definitions.templates.map(template => [template.name, template]))
            };
            const fieldNameOf = field => typeof field === 'string' ? field.split(':')[0].trim() : field.name;
            const fieldTypeOf = field => typeof field === 'string' ? field.split(':')[1]?.trim() : field.type;
            const templateMembers = (type, visited = new Set()) => {
                if (!templates[type] || visited.has(type)) return null;
                visited.add(type);
                const info = templates[type];
                const parent = templateMembers(info.parent, visited);
                const fields = new Map((parent?.fields || []).map(field => [fieldNameOf(field), field]));
                const methods = new Map((parent?.methods || []).map(method => [method.name, method]));
                for (const field of info.fields || []) fields.set(fieldNameOf(field), field);
                for (const name of info.alarms || []) fields.set(name, { name, type: 'Alarm', alarm: true });
                for (const method of info.methods || []) methods.set(method.name, method);
                return { ...info, fields: [...fields.values()], methods: [...methods.values()] };
            };

            
            // Si on est après un point, proposer les membres (champs/méthodes)
            const initializer = findInitializer(definitions.maskedSource, offset);
            if (initializer?.type) {
                const context = window.TemplateDocument.initializerCompletion(
                    definitions.maskedSource.slice(initializer.brace), offset - initializer.brace);
                if (context) {
                    const cursor = offset - initializer.brace;
                    const fieldRange = {
                        ...range,
                        startColumn: position.column + context.start - cursor,
                        endColumn: position.column + context.end - cursor,
                    };
                    const fields = templateMembers(initializer.type)?.fields || [];
                    return { suggestions: fields.flatMap(field => {
                        const name = fieldNameOf(field);
                        if (field.alarm || context.provided.has(name) || !name.toLowerCase().startsWith(context.prefix)) return [];
                        return [{
                            label: name,
                            kind: monaco.languages.CompletionItemKind.Field,
                            insertText: context.hasColon ? name : name + ': ',
                            detail: fieldTypeOf(field),
                            range: fieldRange,
                        }];
                    }) };
                }
            }
            if (completion?.triggerCharacter === '{' || completion?.triggerCharacter === ',') {
                return { suggestions: [] };
            }

            const methodSuggestion = (method, type, implicitReceiver = false) => {
                const params = method.params || [];
                const signature = params.map(param => typeof param === 'string' ? param : `${param.name}: ${param.type}`).join(', ');
                const argumentsSnippet = params.map((param, index) => {
                    const name = typeof param === 'string' ? param.split(':')[0].trim() : param.name;
                    return `\${${index + 1}:${name}}`;
                }).join(', ');
                return {
                    label: method.name,
                    kind: monaco.languages.CompletionItemKind.Method,
                    insertText: `${implicitReceiver ? 'self.' : ''}${method.name}(${argumentsSnippet})`,
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    detail: `${type}.${method.name}(${signature}) : ${method.returnType}`,
                    documentation: method.description,
                    sortText: implicitReceiver ? `0_${method.name}` : undefined,
                    range
                };
            };

            if (afterDot) {
                const memberPath = dotMatch[1].split('.');
                const instanceName = memberPath[0];
                let fieldPathStart = 1;
                const findGlobalInstance = instances => {
                    for (let length = memberPath.length; length >= 1; length--) {
                        const name = memberPath.slice(0, length).join('.');
                        const instance = instances.find(gi => gi.name === name ||
                            (length === 1 && gi.name.split('.').pop() === name));
                        if (instance) {
                            fieldPathStart = length;
                            return instance;
                        }
                    }
                    return null;
                };
                
                // Détecter le type de l'instance
                if (instanceName === 'self' && !owner) return { suggestions: [] };
                const parameter = activeMethod?.params.find(param => param.name === instanceName);
                let instanceType = instanceName === 'self' ? owner.name : parameter?.type;
                
                // Vérifier si c'est une instance globale (depuis l'API ou en chargeant le snapshot)
                if (!instanceType && window.InstantServiceBuiltins && window.InstantServiceBuiltins.globalInstances) {
                    const instances = window.InstantServiceBuiltins.globalInstances();
                    
                    // Chercher par nom complet ou par nom court (partie après le '.')
                    const globalInst = findGlobalInstance(instances);
                    if (globalInst) {
                        instanceType = globalInst.template;
                    }
                }
                
                // Si pas trouvé, recharger depuis le snapshot au cas où
                if (!instanceType) {
                    try {
                        const snapshot = await fetch(`${SERVER_URL}/api/context/snapshot`).then(r => r.json());
                        const globalInst = findGlobalInstance(snapshot.global_instances || []);
                        if (globalInst) {
                            instanceType = globalInst.template;
                        }
                    } catch (e) {
                        console.warn('Impossible de charger le snapshot du contexte:', e);
                    }
                }
                
                // Si pas d'instance globale, vérifier dans les variables locales
                if (!instanceType) {
                    // Chercher dans les définitions locales (var x = new Template {})
                    const varMatch = code.match(new RegExp(`var\\s+${instanceName}\\s*=\\s*new\\s+(\\w+)`, 'i'));
                    if (varMatch) {
                        instanceType = varMatch[1];
                    }
                }

                if (!instanceType && owner) {
                    const field = templateMembers(owner.name)?.fields.find(field => fieldNameOf(field) === instanceName);
                    if (field) instanceType = fieldTypeOf(field);
                }

                // Suivre le type de chaque attribut du chemin avant de proposer ses membres.
                const resolvedRoot = !!instanceType;
                for (const fieldName of memberPath.slice(fieldPathStart)) {
                    const field = templateMembers(instanceType)?.fields.find(field => fieldNameOf(field) === fieldName);
                    instanceType = field ? fieldTypeOf(field) : null;
                    if (!instanceType) break;
                }
                if (resolvedRoot && !instanceType) return { suggestions: [] };
                
                // Si on a trouvé le type, proposer ses champs et méthodes
                if (instanceType) {
                    // Chercher dans les templates chargés depuis l'API
                    const templateInfo = templateMembers(instanceType);
                    
                    if (templateInfo) {
                        // Ajouter les champs
                        for (const field of (templateInfo.fields || [])) {
                            const fieldName = field.name || (typeof field === 'string' ? field.split(':')[0].trim() : '');
                            const fieldType = field.type || (typeof field === 'string' ? field.split(':')[1]?.trim() : '') || 'any';
                            if (fieldName) {
                                suggestions.push({
                                    label: fieldName,
                                    kind: monaco.languages.CompletionItemKind.Field,
                                    insertText: fieldName,
                                    detail: `${instanceType}.${fieldName}: ${fieldType}`,
                                    documentation: `Champ ${fieldName} du template ${instanceType}`,
                                    range: range
                                });
                            }
                        }
                        
                        // Ajouter les méthodes
                        for (const method of templateInfo.methods || []) {
                            suggestions.push(methodSuggestion(method, instanceType));
                        }
                    }
                } else {
                    // Si on ne connaît pas le type, proposer tout
                    // Proposer les méthodes des types builtin (string, list, map, range)
                    const types = window.InstantServiceBuiltins.types();
                    
                    // Pour chaque type builtin
                    for (const typeName in types) {
                        const typeInfo = types[typeName];
                        
                        // Ajouter les champs si présents
                        for (const field of (typeInfo.fields || [])) {
                            const fieldParts = typeof field === 'string' ? field.split(':') : [field.name, field.type];
                            const fieldName = fieldParts[0].trim();
                            const fieldType = fieldParts[1] ? fieldParts[1].trim() : 'any';
                            suggestions.push({
                                label: fieldName,
                                kind: monaco.languages.CompletionItemKind.Field,
                                insertText: fieldName,
                                detail: `${typeName}.${fieldName}: ${fieldType}`,
                                documentation: `Champ ${fieldName} du type ${typeName}`,
                                range: range
                            });
                        }
                        
                        // Ajouter les méthodes
                        for (const method of (typeInfo.methods || [])) {
                            const paramSignature = method.params.join(', ');
                            const paramSnippet = method.params.map((p, i) => {
                                const paramName = p.split(':')[0].trim();
                                return `\${${i + 1}:${paramName}}`;
                            }).join(', ');
                            
                            suggestions.push({
                                label: method.name,
                                kind: monaco.languages.CompletionItemKind.Method,
                                insertText: `${method.name}(${paramSnippet})`,
                                insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                                detail: `${typeName}.${method.name}(${paramSignature}) : ${method.returnType}`,
                                documentation: method.description,
                                range: range
                            });
                        }
                    }
                    
                    // Proposer aussi tous les templates
                    const templates = window.InstantServiceBuiltins.templates();
                    
                    // Proposer les champs et méthodes de tous les templates définis
                    for (const templateName in templates) {
                        const template = templates[templateName];
                        
                        // Proposer les champs du template
                        for (const field of (template.fields || [])) {
                            const fieldName = field.name || field.split(':')[0].trim();
                            const fieldType = field.type || field.split(':')[1]?.trim() || 'any';
                            suggestions.push({
                                label: fieldName,
                                kind: monaco.languages.CompletionItemKind.Field,
                                insertText: fieldName,
                                detail: `${templateName}.${fieldName}: ${fieldType}`,
                                documentation: `Champ ${fieldName} de type ${fieldType}`,
                                range: range
                            });
                        }
                        

                    }
                }
                
                return { suggestions };
            }
            
            // Suggestions des fonctions définies dans le code
            for (const func of definitions.functions) {
                const paramSignature = func.params.map(p => `${p.name}: ${p.type}`).join(', ');
                const paramSnippet = func.params.map((p, i) => `\${${i + 1}:${p.name}}`).join(', ');
                suggestions.push({
                    label: func.name,
                    kind: monaco.languages.CompletionItemKind.Function,
                    insertText: `${func.name}(${paramSnippet})`,
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    detail: `function ${func.name}(${paramSignature}) : ${func.returnType}`,
                    documentation: `Fonction définie dans le code`,
                    range: range
                });
            }
            
            // Suggestions des templates définis dans le code
            for (const template of definitions.templates) {
                const fieldsInfo = template.fields.map(f => `${f.name}: ${f.type}`).join(', ');
                suggestions.push({
                    label: template.name,
                    kind: monaco.languages.CompletionItemKind.Class,
                    insertText: template.name,
                    detail: `template ${template.name}${template.parent ? ` extends ${template.parent}` : ''}`,
                    documentation: `Template avec champs: ${fieldsInfo || 'aucun'}`,
                    range: range
                });
                
                // Ajouter aussi le snippet "new Template"
                if (template.fields.length > 0) {
                    const fieldSnippets = template.fields.map((f, i) => `        ${f.name}: \${${i + 1}:value}`).join(',\n');
                    suggestions.push({
                        label: `new ${template.name}`,
                        kind: monaco.languages.CompletionItemKind.Snippet,
                        insertText: `new ${template.name} {\n${fieldSnippets}\n    }`,
                        insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                        detail: `Créer une instance de ${template.name}`,
                        documentation: `Instancier le template ${template.name} avec tous ses champs`,
                        range: range
                    });
                } else {
                    suggestions.push({
                        label: `new ${template.name}`,
                        kind: monaco.languages.CompletionItemKind.Snippet,
                        insertText: `new ${template.name} {}`,
                        detail: `Créer une instance de ${template.name}`,
                        documentation: `Instancier le template ${template.name}`,
                        range: range
                    });
                }
            }
            
            const parameterNames = new Set();
            for (const parameter of activeMethod?.params || []) {
                parameterNames.add(parameter.name);
                suggestions.push({
                    label: parameter.name,
                    kind: monaco.languages.CompletionItemKind.Variable,
                    insertText: parameter.name,
                    detail: parameter.type,
                    range
                });
            }
            const ownerMembers = templateMembers(owner?.name);
            for (const method of ownerMembers?.methods || []) {
                suggestions.push(methodSuggestion(method, owner.name, true));
            }
            for (const field of ownerMembers?.fields || []) {
                const name = fieldNameOf(field);
                if (parameterNames.has(name)) continue;
                suggestions.push({
                    label: name,
                    kind: monaco.languages.CompletionItemKind.Field,
                    insertText: name,
                    detail: `${owner.name}.${name}: ${fieldTypeOf(field) || 'any'}`,
                    sortText: `0_${name}`,
                    range
                });
            }

            // Suggestions des variables locales
            for (const varName of definitions.variables) {
                suggestions.push({
                    label: varName,
                    kind: monaco.languages.CompletionItemKind.Variable,
                    insertText: varName,
                    detail: 'Variable locale',
                    range: range
                });
            }
            
            // Instances globales depuis l'API
            if (window.InstantServiceBuiltins && window.InstantServiceBuiltins.globalInstances) {
                const instances = window.InstantServiceBuiltins.globalInstances();
                for (const instance of instances) {
                    // Extraire le nom de l'instance (partie après le '.')
                    const instanceName = instance.name.includes('.') 
                        ? instance.name.split('.').pop() 
                        : instance.name;
                    
                    suggestions.push({
                        label: instanceName,
                        kind: monaco.languages.CompletionItemKind.Variable,
                        insertText: instanceName,
                        detail: `Instance globale de ${instance.template}`,
                        documentation: `Instance globale du template ${instance.template} (${instance.name})`,
                        range: range
                    });
                }
            }
            
            // Fonctions natives builtin
            if (window.InstantServiceBuiltins && window.InstantServiceBuiltins.functions) {
                for (const func of window.InstantServiceBuiltins.functions()) {
                    const paramSnippet = func.params.map((p, i) => `\${${i + 1}:${p.split(':')[0].trim()}}`).join(', ');
                    suggestions.push({
                        label: func.name,
                        kind: monaco.languages.CompletionItemKind.Function,
                        insertText: `${func.name}(${paramSnippet})`,
                        insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                        detail: `${func.name}(${func.params.join(', ')}) : ${func.returnType}`,
                        documentation: func.description,
                        range: range
                    });
                }
            }
            
            // Templates chargés depuis l'API
            if (window.InstantServiceBuiltins && window.InstantServiceBuiltins.templates) {
                const apiTemplates = window.InstantServiceBuiltins.templates();
                for (const templateName in apiTemplates) {
                    const template = apiTemplates[templateName];
                    const fieldsInfo = template.fields.map(f => {
                        const name = f.name || f.split(':')[0]?.trim() || '';
                        const type = (typeof f === 'string' ? f.split(':')[1]?.trim() : f.type) || 'any';
                        return `${name}: ${type}`;
                    }).join(', ');
                    
                    suggestions.push({
                        label: templateName,
                        kind: monaco.languages.CompletionItemKind.Class,
                        insertText: templateName,
                        detail: `template ${templateName}`,
                        documentation: `Template avec champs: ${fieldsInfo || 'aucun'}`,
                        range: range
                    });
                    
                    if (templateName === 'Alarm') continue;
                    // Ajouter aussi le snippet "new Template" si le template a des champs
                    if (template.fields && template.fields.length > 0) {
                        const fieldSnippets = template.fields.map((f, i) => {
                            const fieldName = f.name || f.split(':')[0]?.trim() || `field${i}`;
                            return `        ${fieldName}: \${${i + 1}:value}`;
                        }).join(',\n');
                        suggestions.push({
                            label: `new ${templateName}`,
                            kind: monaco.languages.CompletionItemKind.Snippet,
                            insertText: `new ${templateName} {\n${fieldSnippets}\n    }`,
                            insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                            detail: `Créer une instance de ${templateName}`,
                            documentation: `Instancier le template ${templateName} avec tous ses champs`,
                            range: range
                        });
                    } else {
                        suggestions.push({
                            label: `new ${templateName}`,
                            kind: monaco.languages.CompletionItemKind.Snippet,
                            insertText: `new ${templateName} {}`,
                            detail: `Créer une instance de ${templateName}`,
                            documentation: `Instancier le template ${templateName}`,
                            range: range
                        });
                    }
                }
            }
            
            // Ajouter les mots-clés et snippets de base
            suggestions.push(...[
                // Mots-clés de structure
                {
                    label: 'template',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'template ${1:Name} {\n    $0\n}',
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    documentation: 'Définit un nouveau template',
                    range: range
                },
                {
                    label: 'function',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    // Syntaxe réelle (voir docs/language/FUNCTIONS.md) : pas d'espace avant les ':',
                    // et le type de retour est omis (implicitement void) plutôt qu'écrit explicitement.
                    insertText: 'function ${1:name}(${2:arg}: ${3:int})${4:: ${5:void}} {\n    $0\n}',
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    documentation: 'Définit une nouvelle fonction',
                    range: range
                },
                {
                    label: 'attribute',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'attribute ${1:name} : ${2:int};',
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    documentation: 'Attribut de template',
                    range: range
                },
                {
                    label: 'alarm',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'alarm ${1:name}(label: "${2:Libellé}") when ${3:condition};',
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    documentation: 'Déclare une alarme de template',
                    range: range
                },
                {
                    label: 'var',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'var ${1:name} = ${2:value};',
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    documentation: 'Déclare une variable locale',
                    range: range
                },
                {
                    label: 'if',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'if (${1:condition}) {\n    $0\n}',
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    documentation: 'Structure conditionnelle',
                    range: range
                },
                {
                    label: 'while',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'while (${1:condition}) {\n    $0\n}',
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    documentation: 'Boucle while',
                    range: range
                },
                {
                    label: 'foreach',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'foreach (${1:item} in ${2:collection}) {\n    $0\n}',
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    documentation: 'Boucle foreach',
                    range: range
                },
                {
                    label: 'return',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'return ${1:value};',
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    documentation: 'Retourne une valeur',
                    range: range
                },
                // Types
                {
                    label: 'int',
                    kind: monaco.languages.CompletionItemKind.TypeParameter,
                    insertText: 'int',
                    documentation: 'Type entier',
                    range: range
                },
                {
                    label: 'float',
                    kind: monaco.languages.CompletionItemKind.TypeParameter,
                    insertText: 'float',
                    documentation: 'Type nombre à virgule flottante',
                    range: range
                },
                {
                    label: 'string',
                    kind: monaco.languages.CompletionItemKind.TypeParameter,
                    insertText: 'string',
                    documentation: 'Type chaîne de caractères',
                    range: range
                },
                {
                    label: 'bool',
                    kind: monaco.languages.CompletionItemKind.TypeParameter,
                    insertText: 'bool',
                    documentation: 'Type booléen (true/false)',
                    range: range
                },
                {
                    label: 'void',
                    kind: monaco.languages.CompletionItemKind.TypeParameter,
                    insertText: 'void',
                    documentation: 'Type void (pas de retour)',
                    range: range
                },
                {
                    label: 'list',
                    kind: monaco.languages.CompletionItemKind.TypeParameter,
                    insertText: 'list<${1:int}>',
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    documentation: 'Type liste',
                    range: range
                },
                {
                    label: 'map',
                    kind: monaco.languages.CompletionItemKind.TypeParameter,
                    insertText: 'map<${1:string}, ${2:int}>',
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    documentation: 'Type map (dictionnaire)',
                    range: range
                },
                // Valeurs littérales
                {
                    label: 'true',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'true',
                    documentation: 'Valeur booléenne vraie',
                    range: range
                },
                {
                    label: 'false',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'false',
                    documentation: 'Valeur booléenne fausse',
                    range: range
                },
                {
                    label: 'null',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'null',
                    documentation: 'Valeur null',
                    range: range
                },
                // Modificateurs
                {
                    label: 'published',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'published',
                    documentation: 'Attribut published',
                    range: range
                },
                {
                    label: 'extends',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'extends ${1:ParentTemplate}',
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    documentation: 'Héritage de template',
                    range: range
                },
                {
                    label: 'new',
                    kind: monaco.languages.CompletionItemKind.Keyword,
                    insertText: 'new ${1:Template} { $0 }',
                    insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
                    documentation: 'Crée une nouvelle instance',
                    range: range
                },
                // Opérateurs nouvellement ajoutés
                {
                    label: '!',
                    kind: monaco.languages.CompletionItemKind.Operator,
                    insertText: '!',
                    documentation: 'Opérateur NOT (négation booléenne)',
                    range: range
                },
                {
                    label: '!=',
                    kind: monaco.languages.CompletionItemKind.Operator,
                    insertText: '!=',
                    documentation: 'Opérateur différent de (not equal)',
                    range: range
                },
            ]);

            return { suggestions: suggestions };
        }
    });

    // Provider pour afficher les informations au survol (hover)
    monaco.languages.registerHoverProvider('instantservice', {
        provideHover: (model, position) => {
            const word = model.getWordAtPosition(position);
            if (!word) return null;

            const code = model.getValue();
            const definitions = parseCodeDefinitions(code);
            
            // Chercher dans les fonctions
            const func = definitions.functions.find(f => f.name === word.word);
            if (func) {
                const paramSignature = func.params.map(p => `${p.name}: ${p.type}`).join(', ');
                return {
                    range: new monaco.Range(
                        position.lineNumber,
                        word.startColumn,
                        position.lineNumber,
                        word.endColumn
                    ),
                    contents: [
                        { value: '**Fonction**' },
                        { value: `\`\`\`instantservice\nfunction ${func.name}(${paramSignature}) : ${func.returnType}\n\`\`\`` }
                    ]
                };
            }
            
            // Chercher dans les templates
            const template = definitions.templates.find(t => t.name === word.word);
            if (template) {
                const fields = template.fields.map(f => `  ${f.name}: ${f.type}`).join('\n');
                const methods = template.methods.map(m => {
                    const params = m.params.map(p => `${p.name}: ${p.type}`).join(', ');
                    return `  function ${m.name}(${params}) : ${m.returnType}`;
                }).join('\n');
                
                return {
                    range: new monaco.Range(
                        position.lineNumber,
                        word.startColumn,
                        position.lineNumber,
                        word.endColumn
                    ),
                    contents: [
                        { value: '**Template**' },
                        { value: `\`\`\`instantservice\ntemplate ${template.name}${template.parent ? ` extends ${template.parent}` : ''}\n\`\`\`` },
                        { value: fields ? `**Champs:**\n\`\`\`\n${fields}\n\`\`\`` : '' },
                        { value: methods ? `**Méthodes:**\n\`\`\`\n${methods}\n\`\`\`` : '' }
                    ].filter(c => c.value)
                };
            }
            
            // Chercher dans les variables
            if (definitions.variables.includes(word.word)) {
                return {
                    range: new monaco.Range(
                        position.lineNumber,
                        word.startColumn,
                        position.lineNumber,
                        word.endColumn
                    ),
                    contents: [
                        { value: '**Variable locale**' },
                        { value: `\`${word.word}\`` }
                    ]
                };
            }

            return null;
        }
    });

    // Configuration du thème
    monaco.editor.defineTheme('instantservice-dark', {
        base: 'vs-dark',
        inherit: true,
        rules: [
            { token: 'keyword', foreground: 'C586C0', fontStyle: 'bold' },
            { token: 'keyword.type', foreground: '4EC9B0', fontStyle: 'bold' },
            { token: 'string', foreground: 'CE9178' },
            { token: 'number', foreground: 'B5CEA8' },
            { token: 'comment', foreground: '6A9955', fontStyle: 'italic' },
            { token: 'operator', foreground: 'D4D4D4' },
            { token: 'type.identifier', foreground: '4EC9B0' },
        ],
        colors: {
            'editor.background': '#1e1e1e',
        }
    });

    // Initialiser l'éditeur (appelé depuis editor.js)
    window.initMonaco = function() {
        return monaco;
    };
});
