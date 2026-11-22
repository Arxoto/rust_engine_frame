//! 战斗单位系统
//!
//! 设计约束:
//! - 护盾只做装载,数值公式是给数值策划的要求,不在代码里体现（初始化生成的防护护盾除外）。
//! - 减益伤害类入参用负值(与 `EffectMeaning::Bad` 语义一致)。
//! - ECS 语义:护盾上限由 [`crate::base_lib::eff_attr::attr_systems`] 每帧依脏标签刷新,
//!   护盾当前值由伤害管线经缓冲消费([`load_shield_or_health_upper`] 仅编排不入值);
//!   即时变更(cost/cut)直接应用,不经缓冲。

use slotmap::DefaultKey;

use crate::{
    base_lib::{
        cores::unify_types::FixedName,
        eff_attr::{
            bound_attr_modifiers::{BoundAttrModifier, BoundAttrModifyDimension},
            bound_attrs::{BoundAttr, BoundRange},
            bounded_attr_effs::AttrAlterEff,
            bounded_attrs::BoundedAttr,
            effects::Effect,
            modifier_collections::ModifierCollection,
        },
    },
    common_impl::combats::{
        combat_additions::ArmorHard,
        combat_inherents::{Belief, Strength},
        damage_systems,
        damages::{SurvivalAttrEff, SurvivalEffBuffer, SurvivalEffType, SurvivalNormalizedAttrEff},
        energies::MagickaEnergyLevel,
        energy_systems,
    },
};

use crate::common_impl::combats::combat_units::*;

const BOUNDED_ATTR_LOWER: f64 = 0.0;

/// 初始化三维的配置参数(由上层传入,不含魔法数字)
pub struct UnitBarsConfig {
    pub health_base: f64,
    pub health_scale: f64,
    pub magicka_base: f64,
    pub magicka_scale: f64,
    pub stamina_max: f64,
    pub magicka_energy_level: MagickaEnergyLevel,
}

/// 角色出生三维(按内禀属性生成,返回所有权装配到实体)
pub struct UnitBars {
    // todo 增加 SurvivalEffBuffer ？
    pub health: Health,
    pub health_upper: HealthUpper,
    pub health_lower: HealthLower,

    pub shield_substitute: ShieldSubstitute,
    pub shield_substitute_upper: ShieldSubstituteUpper,

    pub shield_defence: ShieldDefence,
    pub shield_defence_upper: ShieldDefenceUpper,

    pub shield_arcane: ShieldArcane,
    pub shield_arcane_upper: ShieldArcaneUpper,

    pub magicka: Magicka,
    pub magicka_upper: MagickaUpper,

    pub ex_energy: ExternalEnergy,
    pub ex_energy_upper: ExternalEnergyUpper,

    pub stamina: Stamina,
    pub stamina_upper: StaminaUpper,
}

pub struct UnitBarsDisplay {
    pub health: f64,
    pub shield_substitute: f64,
    pub shield_defence: f64,
    pub shield_arcane: f64,
    pub survival: f64,
    pub magicka: f64,
}

impl UnitBars {
    pub fn display_val(&self) {
        // todo 增加复合属性的渲染显示函数
    }
}

pub struct UnitEffs {
    // todo 增加 SurvivalEffBuffer ？
    pub health_upper: HealthUpperEffs,
    pub health_lower: HealthLowerEffs,

    pub shield_substitute_upper: ShieldSubstituteUpperEffs,
    pub shield_defence_upper: ShieldDefenceUpperEffs,
    pub shield_arcane_upper: ShieldArcaneUpperEffs,

    pub magicka_upper: MagickaUpperEffs,
    pub ex_energy_upper: ExternalEnergyUpperEffs,

    pub stamina_upper: StaminaUpperEffs,
}

impl Default for UnitEffs {
    fn default() -> Self {
        Self {
            health_upper: HealthUpperEffs(ModifierCollection::new()),
            health_lower: HealthLowerEffs(ModifierCollection::new()),
            shield_substitute_upper: ShieldSubstituteUpperEffs(ModifierCollection::new()),
            shield_defence_upper: ShieldDefenceUpperEffs(ModifierCollection::new()),
            shield_arcane_upper: ShieldArcaneUpperEffs(ModifierCollection::new()),
            magicka_upper: MagickaUpperEffs(ModifierCollection::new()),
            ex_energy_upper: ExternalEnergyUpperEffs(ModifierCollection::new()),
            stamina_upper: StaminaUpperEffs(ModifierCollection::new()),
        }
    }
}

/// 生成三维:按内禀属性返回血量/平衡/能量的所有权
///
/// 由上层在角色创建时调用一次,将结果装配到实体组件。
/// - 血量:`current = max`,经 [`damage_systems::calc_health_max`]
/// - 平衡:`current = max = config.stamina_max`(与任何内禀属性无关,所有角色相等)
/// - 能量:`current = 0`、`max` 经 [`energy_systems::calc_magicka_max`]
pub fn gen_unit_bars(strength: &Strength, belief: &Belief, config: &UnitBarsConfig) -> UnitBars {
    let health_max =
        damage_systems::calc_health_max(config.health_base, config.health_scale, strength);
    let magicka_max = energy_systems::calc_magicka_max(
        config.magicka_base,
        config.magicka_scale,
        belief,
        &config.magicka_energy_level,
    );

    UnitBars {
        health: Health(BoundedAttr::new(health_max)),
        health_upper: HealthUpper(BoundAttr::new(health_max)),
        health_lower: HealthLower(BoundAttr::new(0.0)),
        shield_substitute: ShieldSubstitute(BoundedAttr::new(0.0)),
        shield_substitute_upper: ShieldSubstituteUpper(BoundAttr::new(0.0)),
        shield_defence: ShieldDefence(BoundedAttr::new(0.0)),
        shield_defence_upper: ShieldDefenceUpper(BoundAttr::new(0.0)),
        shield_arcane: ShieldArcane(BoundedAttr::new(0.0)),
        shield_arcane_upper: ShieldArcaneUpper(BoundAttr::new(0.0)),

        magicka: Magicka(BoundedAttr::new(0.0)),
        magicka_upper: MagickaUpper(BoundAttr::new(magicka_max)),
        ex_energy: ExternalEnergy(BoundedAttr::new(0.0)),
        ex_energy_upper: ExternalEnergyUpper(BoundAttr::new(0.0)),

        stamina: Stamina(BoundedAttr::new(config.stamina_max)),
        stamina_upper: StaminaUpper(BoundAttr::new(config.stamina_max)),
    }
}

/// 根据外赋属性计算并生成初始的防护护盾值
pub fn gen_shield_defence<S: FixedName>(
    armor_hard: &ArmorHard,
    from_name: S,
    effect_name: S,
) -> (BoundAttrModifier, SurvivalAttrEff<S>) {
    let shield_defence_val = damage_systems::calc_defence_shield(armor_hard);
    let effect = Effect::new(from_name, effect_name, shield_defence_val);

    let (bound_eff, alter_eff) = AttrAlterEff::gen_effs_for_upper_bound_by_val(effect);
    let svv_eff =
        SurvivalAttrEff::new_from_alter_eff(SurvivalEffType::OnlyShieldDefence, alter_eff);

    (bound_eff, svv_eff)
}

/// 生成提升生命值/护盾效果
pub fn gen_survival_upper<S: FixedName>(
    upper_bound: &BoundAttr,
    svv_type: SurvivalEffType,
    eff_type: BoundAttrModifyDimension,
    effect: Effect<S>,
) -> (BoundAttrModifier, SurvivalAttrEff<S>) {
    let (bound_eff, alter_eff) =
        AttrAlterEff::gen_effs_for_upper_bound(upper_bound, eff_type, effect);
    let svv_eff = SurvivalAttrEff::new_from_alter_eff(svv_type, alter_eff);

    (bound_eff, svv_eff)
}

/// 装载护盾: 编排"上限效果入容器 + 当前值效果入缓冲"
///
/// **不做同步修改** 由 system 驱动更新
#[must_use]
pub fn load_shield_or_health_upper<S: FixedName>(
    shield_effs: &mut ModifierCollection<BoundAttrModifier>,
    svv_eff_buffer: &mut SurvivalEffBuffer<S>,
    bounds_eff: BoundAttrModifier,
    value_eff: SurvivalNormalizedAttrEff<S>,
) -> DefaultKey {
    svv_eff_buffer.push(value_eff);
    shield_effs.insert(bounds_eff)
}

/// 削韧: 削减平衡
///
/// 由于设计比较简单，无需通过 buffer ，直接修改 pending
pub fn cut_stamina<S: FixedName>(
    stamina: &mut Stamina,
    stamina_upper: &StaminaUpper,
    eff: AttrAlterEff<S>,
) {
    let bounded_attr = &mut stamina.0;
    let abs_val = eff.calc_alter_val(bounded_attr, &stamina_upper.0);
    bounded_attr.apply_alter(abs_val)
}

/// 由于一帧内的削韧都没有应用钳制，因此在帧末尾需要调用钳制方法
pub fn clamp_stamina<S: FixedName>(stamina: &mut Stamina, stamina_upper: &StaminaUpper) {
    let bounded_attr = &mut stamina.0;
    bounded_attr.clamp_by(BoundRange::new(BOUNDED_ATTR_LOWER, &stamina_upper.0));
}
