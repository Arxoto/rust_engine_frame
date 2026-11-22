use strum_macros::EnumIter;

use crate::base_lib::{
    cores::unify_types::FixedName,
    eff_attr::{
        attr_layers::{AttrLayerEffType, AttrLayerType},
        bound_attr_modifiers::BoundAttrModifier,
        bound_attrs::{BoundAttr, BoundRange},
        bounded_attrs::BoundedAttr,
        compound_attr_systems::{CompoundAttr, CompoundAttrBound},
        effects::Effect,
        modifier_collections::ModifierCollection,
    },
};

// region: 属性定义

/// 魔能（气势） 被战时评价系统控制； 基础值被【信念】的基础值和能级系统影响
pub struct Magicka(pub BoundedAttr);

/// 外部能源 环境逸散的自由态能量
///
/// 不参与评分系统，根据想要的效果选择：不足以支撑完整施法时是否会损耗自身蓝量
pub struct ExternalEnergy(pub BoundedAttr);

pub struct MagickaUpper(pub BoundAttr);
pub struct MagickaUpperEffs(pub ModifierCollection<BoundAttrModifier>);
pub struct ExternalEnergyUpper(pub BoundAttr);
pub struct ExternalEnergyUpperEffs(pub ModifierCollection<BoundAttrModifier>);

pub const MAGICKA_ENERGY_LOWER: f64 = 0.0;

// endregion

// region: 属性层级

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter)]
pub enum EnergyAttrLayer {
    Magicka,
    ExternalEnergy,
}

impl AttrLayerType for EnergyAttrLayer {
    fn get_next(&self) -> Self {
        match self {
            EnergyAttrLayer::Magicka => Self::Magicka,
            EnergyAttrLayer::ExternalEnergy => Self::Magicka,
        }
    }

    fn get_layer(&self) -> u8 {
        match self {
            EnergyAttrLayer::Magicka => 0,
            EnergyAttrLayer::ExternalEnergy => 1,
        }
    }
}

// endregion

// region: 效果定义

/// 能量消耗统一路径
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter)]
pub enum EnergyEffType {
    /// 额外能量不足时消耗自身法力
    Standard,
    /// 仅消耗自身法力
    OnlyMagicka,
    /// 额外能量不足时也能强制释放
    OnlyExternalEnergy,
}

impl AttrLayerEffType for EnergyEffType {
    type LayerType = EnergyAttrLayer;

    fn start_at(&self) -> Self::LayerType {
        match self {
            EnergyEffType::Standard => EnergyAttrLayer::ExternalEnergy,
            EnergyEffType::OnlyMagicka => EnergyAttrLayer::Magicka,
            EnergyEffType::OnlyExternalEnergy => EnergyAttrLayer::ExternalEnergy,
        }
    }

    fn stop_at(&self) -> Self::LayerType {
        match self {
            EnergyEffType::Standard => EnergyAttrLayer::Magicka,
            EnergyEffType::OnlyMagicka => EnergyAttrLayer::Magicka,
            EnergyEffType::OnlyExternalEnergy => EnergyAttrLayer::ExternalEnergy,
        }
    }
}

// endregion

// region: 归一化效果

/// 归一化后的效果
///
/// 使用 [`super::energy_systems::normalize_energy_eff`]
#[derive(Debug)]
pub struct EnergyNormalizedAttrEff<S: FixedName> {
    pub(super) cost_type: EnergyEffType,
    pub(super) eff: Effect<S>,
}

impl<S: FixedName> EnergyNormalizedAttrEff<S> {
    pub fn get_eff_val(&self) -> f64 {
        self.eff.get_effect_value()
    }
}

// endregion

// region: 实现复合属性

pub struct EnergyAttrRef<'a> {
    pub magicka: &'a mut Magicka,
    pub ex_energy: &'a mut ExternalEnergy,
}

impl CompoundAttr<EnergyEffType> for EnergyAttrRef<'_> {
    fn get_attr_mut(
        &mut self,
        layer_type: <EnergyEffType as AttrLayerEffType>::LayerType,
    ) -> &mut BoundedAttr {
        match layer_type {
            EnergyAttrLayer::Magicka => &mut self.magicka.0,
            EnergyAttrLayer::ExternalEnergy => &mut self.ex_energy.0,
        }
    }
}

pub struct EnergyBoundRef<'a> {
    pub magicka_upper: &'a MagickaUpper,
    pub ex_energy_upper: &'a ExternalEnergyUpper,
}

impl CompoundAttrBound<EnergyEffType> for EnergyBoundRef<'_> {
    fn gen_bound_range(
        &self,
        layer_type: <EnergyEffType as AttrLayerEffType>::LayerType,
    ) -> BoundRange {
        match layer_type {
            EnergyAttrLayer::Magicka => {
                BoundRange::new(MAGICKA_ENERGY_LOWER, &self.magicka_upper.0)
            }
            EnergyAttrLayer::ExternalEnergy => {
                BoundRange::new(MAGICKA_ENERGY_LOWER, &self.ex_energy_upper.0)
            }
        }
    }
}

// endregion

// region: 魔法能级

/// 魔法能级划分
pub struct MagickaEnergyLevel(f64, f64, f64);

impl MagickaEnergyLevel {
    pub const fn new(l0: f64, l1: f64, l2: f64) -> MagickaEnergyLevel {
        MagickaEnergyLevel(l0, l1, l2)
    }

    pub fn max_energy(&self, v: f64) -> f64 {
        if v <= self.0 {
            self.0
        } else if v <= self.1 {
            self.1
        } else {
            self.2
        }
    }
}

// endregion

#[cfg(test)]
mod tests {
    use strum::IntoEnumIterator;

    use crate::base_lib::eff_attr::attr_layers::attr_layer_system;

    use super::*;

    #[test]
    fn check_attr_layer() {
        for ele in EnergyAttrLayer::iter() {
            attr_layer_system::check_attr_layer(ele);
        }
    }

    #[test]
    fn check_attr_eff() {
        for ele in EnergyEffType::iter() {
            attr_layer_system::check_attr_layer_eff_type(ele);
        }
    }

    // 因为目前能量消耗只有一种路径，因此没有预置顺序，无需检查效果排序
    #[test]
    fn check_attr_eff_sort() {}
}
