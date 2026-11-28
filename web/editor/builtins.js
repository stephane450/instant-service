// Définition dynamique des fonctions natives et types builtin pour l'autocomplétion
// Ces données sont chargées depuis l'API REST

// Variables globales pour stocker les métadonnées
let NATIVE_FUNCTIONS = [];
let BUILTIN_TYPES = {};
let TEMPLATES = {};
let GLOBAL_INSTANCES = [];

// Charger les métadonnées depuis l'API REST
async function loadEditorMetadata() {
    try {
        const response = await fetch(`${SERVER_URL}/api/context/metadata`);
        await window.checkApiResponse(response);
        
        const metadata = await response.json();
        
        // Convertir les builtins
        NATIVE_FUNCTIONS = metadata.builtins.map(b => ({
            name: b.name,
            params: b.params,
            returnType: b.return_type,
            description: `Fonction built-in: ${b.name}`
        }));
        
        // Convertir les templates
        BUILTIN_TYPES = {};
        TEMPLATES = {};
        
        metadata.templates.forEach(t => {
            const templateInfo = {
                parent: t.parent,
                alarms: t.alarms || [],
                fields: t.fields.map(f => ({ name: f.name, type: f.field_type })),
                methods: t.methods.map(m => ({
                    name: m.name,
                    params: m.params,
                    returnType: m.return_type,
                    description: `Méthode de ${t.name}`
                }))
            };
            
            if (t.is_builtin) {
                BUILTIN_TYPES[t.name] = templateInfo;
            } else {
                TEMPLATES[t.name] = templateInfo;
            }
        });
        
        // Charger aussi les instances globales depuis le snapshot
        try {
            const snapshotResp = await fetch(`${SERVER_URL}/api/context/snapshot`);
            await window.checkApiResponse(snapshotResp);
            const snapshot = await snapshotResp.json();
            GLOBAL_INSTANCES = snapshot.global_instances || [];
        } catch (e) {
            console.warn('Impossible de charger les instances globales:', e);
        }
        
       
        
        return true;
    } catch (error) {
        console.error('Erreur lors du chargement des métadonnées:', error);
        return false;
    }
}

// Export pour utilisation dans l'autocomplétion
window.InstantServiceBuiltins = {
    functions: () => NATIVE_FUNCTIONS,
    types: () => BUILTIN_TYPES,
    templates: () => {
        // Retourne tous les templates (builtin + user-defined)
        return { ...BUILTIN_TYPES, ...TEMPLATES };
    },
    globalInstances: () => GLOBAL_INSTANCES,
    loadMetadata: loadEditorMetadata
};

