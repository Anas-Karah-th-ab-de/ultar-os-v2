//! Listing: the panels and items a caller should see on this device.

use super::{slot_of, Core};
use crate::access::Caller;
use crate::error::SettingsError;
use crate::schema::{
    InstanceKind, KeyTemplate, Panel, Resolved, Risk, Scope, SettingDef, ValueType,
};
use ultar_bus::messages::settings::{
    ChoiceInfo, ItemInfo, ItemKind, PanelInfo, RiskInfo, ScopeInfo,
};
use ultar_bus::{Text, TextArg};
use ultar_profile::{visible_panels, Capabilities};

/// Most apps listed per app-keyed setting, so that an answer always fits
/// into one bus frame. Apps beyond that are still reachable by key.
pub const MAX_LISTED_APPS: usize = 128;

/// Whether a panel is shown on a device with these capabilities: the rule
/// of `ultar-profile` where it knows the panel, plus "needs a display" for
/// the shell panels it does not know.
pub fn panel_visible(panel: Panel, capabilities: &Capabilities) -> bool {
    let by_profile = panel
        .profile_panel()
        .is_none_or(|id| visible_panels(capabilities).contains(&id));
    by_profile && (!panel.needs_display() || capabilities.has_display())
}

fn item_kind(def: &SettingDef) -> ItemKind {
    match def.value_type {
        ValueType::Bool => ItemKind::Toggle,
        ValueType::Int { min, max, step } => ItemKind::Integer { min, max, step },
        ValueType::Float { min, max, step } => ItemKind::Decimal { min, max, step },
        ValueType::Enum(_) | ValueType::Language => ItemKind::Choice {
            choices: def
                .value_type
                .choices()
                .unwrap_or_default()
                .iter()
                .map(|choice| ChoiceInfo {
                    id: (*choice).to_owned(),
                    label: choice_label(def, choice),
                })
                .collect(),
        },
        ValueType::Text(format) => ItemKind::Text {
            format: format.name().to_owned(),
        },
        ValueType::List { item, max_len } => ItemKind::List {
            format: item.name().to_owned(),
            max_len: u32::try_from(max_len).unwrap_or(u32::MAX),
        },
    }
}

/// The label of a choice: its catalog key; a language installed as a pack has none and is
/// named in its own language.
fn choice_label(def: &SettingDef, choice: &str) -> Text {
    let key = def.choice_key(choice);
    if def.key != crate::schema::LANGUAGE_SETTING || crate::i18n::has_key(&key) {
        return Text::key(&key);
    }
    match ultar_i18n::Lang::parse(choice) {
        Some(lang) => Text::key(crate::i18n::LANGUAGE_NAME_KEY)
            .with(TextArg::Verbatim(lang.native_name().to_owned())),
        None => Text::key(&key),
    }
}

fn risk_info(risk: Risk) -> RiskInfo {
    match risk {
        Risk::Safe => RiskInfo::Safe,
        Risk::ConfirmRevert { seconds } => RiskInfo::ConfirmRevert { seconds },
        Risk::AdminOnly => RiskInfo::AdminOnly,
    }
}

fn scope_info(scope: Scope) -> ScopeInfo {
    match scope {
        Scope::System => ScopeInfo::System,
        Scope::User => ScopeInfo::User,
        Scope::DisplayCombination => ScopeInfo::DisplayCombination,
    }
}

impl Core {
    fn item(&self, caller: &Caller, found: &Resolved<'_>, template: bool) -> ItemInfo {
        let def = found.def;
        let instance = found.instance.as_deref();
        ItemInfo {
            key: found.key.clone(),
            label: Text::key(&def.label_key()),
            description: Text::key(&def.description_key()),
            kind: item_kind(def),
            value: self.effective(found).into(),
            default: self.default_value(def, instance).into(),
            risk: risk_info(def.risk),
            scope: scope_info(def.scope),
            writable: caller.may_write(def)
                && (def.risk != Risk::AdminOnly || caller.admin_reachable(def)),
            pending: self.pending.contains_key(&found.key),
            template,
        }
    }

    /// Instances of an app-keyed setting that have a stored value.
    fn stored_instances(&self, def: &SettingDef, template: &KeyTemplate) -> Vec<String> {
        self.store
            .keys(slot_of(def.scope, &self.combo))
            .filter_map(|key| template.matches(key).flatten().map(str::to_owned))
            .take(MAX_LISTED_APPS)
            .collect()
    }

    fn items_of(&self, caller: &Caller, def: &SettingDef, items: &mut Vec<ItemInfo>) {
        let Some(template) = KeyTemplate::parse(def.key) else {
            return;
        };
        let concrete = |instance: Option<&str>| Resolved {
            def,
            key: template.instantiate(instance),
            instance: instance.map(str::to_owned),
        };
        match def.instance {
            InstanceKind::None => items.push(self.item(caller, &concrete(None), false)),
            InstanceKind::Display => {
                for id in self.display_ids() {
                    items.push(self.item(caller, &concrete(Some(&id)), false));
                }
            }
            InstanceKind::App => {
                // The family itself, so the app can build keys for apps the
                // service has no stored value for yet.
                let family = Resolved {
                    def,
                    key: def.key.to_owned(),
                    instance: None,
                };
                items.push(self.item(caller, &family, true));
                for id in self.stored_instances(def, &template) {
                    items.push(self.item(caller, &concrete(Some(&id)), false));
                }
            }
        }
    }

    /// The panels and items the caller should see: panels whose rule the
    /// device meets, items whose capabilities the device has. Each item
    /// says whether this caller may change it. `panel` restricts the answer
    /// to one panel.
    pub fn list(
        &self,
        caller: &Caller,
        panel: Option<&str>,
    ) -> Result<Vec<PanelInfo>, SettingsError> {
        let only = match panel {
            Some(id) => Some(Panel::parse(id).ok_or(SettingsError::BadRequest)?),
            None => None,
        };
        let capabilities = self.capabilities();
        let mut panels = Vec::new();
        for panel in Panel::ALL {
            if only.is_some_and(|only| only != panel) || !panel_visible(panel, &capabilities) {
                continue;
            }
            let mut items = Vec::new();
            for def in self.registry.panel_defs(panel) {
                if capabilities.flags.contains_all(def.requires) {
                    self.items_of(caller, def, &mut items);
                }
            }
            if !items.is_empty() {
                panels.push(PanelInfo {
                    id: panel.id().to_owned(),
                    title: Text::key(&panel.title_key()),
                    items,
                });
            }
        }
        Ok(panels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// S27 in Region & Language: a language installed as a pack is offered with its own name,
    /// the built-in ones keep their catalog keys.
    #[test]
    fn a_language_pack_is_offered_with_its_own_name() {
        let root = std::env::temp_dir().join(format!("settingsd-lang-{}", std::process::id()));
        let dir = root.join("fa");
        std::fs::create_dir_all(&dir).unwrap();
        let toml = "tag = \"fa\"\nname = \"فارسی\"\ndirection = \"rtl\"\nscript = \"Arab\"\nplural = \"fa\"\n";
        std::fs::write(dir.join("lang.toml"), toml).unwrap();
        ultar_i18n::registry::register_dir(&dir).unwrap();
        let def = SettingDef::choice("region.language", Panel::Region, &["ar", "fa"], "ar");
        let ItemKind::Choice { choices } = item_kind(&def) else {
            panic!("a choice");
        };
        assert_eq!(
            choices[0].label,
            Text::key("settings.region.language.choice.ar")
        );
        let own_name =
            Text::key(crate::i18n::LANGUAGE_NAME_KEY).with(TextArg::Verbatim("فارسی".to_owned()));
        assert_eq!(choices[1].label, own_name);
        let _ = std::fs::remove_dir_all(root);
    }
}
