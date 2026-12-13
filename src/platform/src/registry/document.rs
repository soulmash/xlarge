use super::Registry;

impl Registry {
    /// The API document, built from the same declarations.
    ///
    /// There is one route, not one per action: a caller names the action in the
    /// body. The document says exactly that, because a document that advertises
    /// URLs the server does not serve is worse than no document.
    pub fn openapi(&self) -> serde_json::Value {
        let actions: Vec<serde_json::Value> = self
            .iter()
            .map(|def| {
                serde_json::json!({
                    "name": def.name,
                    "module": def.name.split('.').next().unwrap_or("other"),
                    "summary": def.summary,
                    "permission": def.permission,
                    "kind": def.kind,
                    "confirm": def.confirm,
                })
            })
            .collect();
        // Only the modules whose manifest names a stage. A module not here is
        // stable, so removing the line from its manifest removes it here.
        let modules: Vec<serde_json::Value> = self
            .tables
            .stages
            .iter()
            .map(|(name, stage)| serde_json::json!({ "name": name, "stage": stage }))
            .collect();
        serde_json::json!({
            "openapi": "3.1.0",
            "info": {
                "title": "Yerly XL",
                "version": env!("CARGO_PKG_VERSION"),
                "description": "One endpoint. Name an action in the body; `x-actions` lists every action this build contains, with the permission it needs. `x-modules` names the modules still in beta; a module not there is stable."
            },
            "paths": {
                "/api/v1/action": {
                    "post": {
                        "operationId": "action",
                        "summary": "Run an action, or open a screen by name",
                        "requestBody": {
                            "required": true,
                            // A2UI names the body `application/a2ui+json`.
                            // A surface id is any string: the schema has no
                            // pattern. The door still reads `application/json`,
                            // which is what a script sends.
                            "content": { "application/a2ui+json": { "schema": {
                                "type": "object",
                                "required": ["action"],
                                "properties": {
                                    "action": { "type": "string", "description": "a name from x-actions, or a screen name" },
                                    "surfaceId": { "type": "string" },
                                    "context": { "type": "object" }
                                }
                            } } }
                        },
                        "responses": {
                            "200": { "description": "the action's result, or the messages that draw a screen" },
                            "400": { "description": "{code, params, field}" },
                            "404": { "description": "{code: \"action.unknown\"}" }
                        }
                    }
                }
            },
            "x-actions": actions,
            "x-modules": modules
        })
    }
}
