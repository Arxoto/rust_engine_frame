//! 堆叠逻辑交由 buff 层实现
//!
//! 堆叠维度
//! - [`super::buff_definition::BuffMeta`] 可以值覆盖、值选取最大值、层数堆叠、修改堆叠上限、修改堆叠削减
//! - [`super::buff_triggers::BuffTrigger`] 可以选择重置触发次数、覆盖触发上限，重置计时、覆盖持续时间
//!
//! 复杂实现举例
//! - 在一定时间内逐渐增强，到时间后触发技能
//!   - buff 在定时触发时给自身增加堆叠层数，而后更新效果
//!   - buff 卸载时移除效果，并发送事件触发技能
//! - 延迟触发
//!   - 祖先 buff 触发时将触发器替换，并开关启动子代 buff 触发逻辑
//!   - 合并 buff 时再次替换触发器，并关闭开关
//!   - buff 自身携带的触发器参数为子代的触发器，因此可以合并时修改触发次数和间隔
//!   - 祖先触发器存储在闭包里，每次合并时仅重置计时
//! - 延迟增强其他 buff
//!   - 堆叠时层数指数增长，重置计时器，结束时产生其他 buff （若为自身 buff 则参考上面设计）
//!   - 产生 buff 推入 buffs ，因为可变引用被持有，所以 ctx 无法携带 buffs ，需要单独设计 buffer_adds 字段
//!   - P.S. [`rm_buff`] 的 ctx 其实是可以携带 buffs 的，但是泛型要求与 [`add_buff`] 的 ctx 类型一致，因此无法实现
//!
//! 对于如何堆叠，应该根据上层业务需求自己判断，不同堆叠优先级可以诞生有趣的策略，如：
//!
//! - 不同效果的延迟、频率、层数上限、层数、强度不同：初始效果决定频率和层数上限、中间快速堆叠层数、最后施加高强度、选择快速冷却的效果延续时长
//! - 某效果根据延迟生效的时长增加伤害，施加重置延迟效果，在最后造成大量伤害，这种机制也可替换成堆叠效果组合（同时施加重置延迟和堆叠层数两种效果）
//!
//! 注意：若允许不同来源的效果可叠加，那么必然会导致伤害结算存在误差：叠加产生的额外收益算谁的，这划分给谁都不合适，也许可以算成团队收益，然后均分

use crate::{
    base_lib::{
        cores::{
            timers::tiny_timer::{CyclicalTrigger, Tickable, TimerView},
            unify_types::FixedName,
        },
        eff_attr::{effects::EffId, upserts::Upsert},
    },
    common_impl::buffs::{
        buff_collections::{BuffCollection, BuffEntity},
        buff_runtimes::{BuffData, BuffLogic, BuffShooter},
    },
};

pub fn add_buff<const SORTED: bool, S: FixedName, Ctx>(
    ctx: &mut Ctx,
    buffs: &mut BuffCollection<SORTED, S, Ctx>,
    buff_data: BuffData<SORTED, S>,
    buff_logic: &impl BuffLogic<SORTED, S, Ctx>,
) {
    let key = buff_data.meta.gen_id();
    match buffs.entry(key) {
        indexmap::map::Entry::Occupied(mut entry) => {
            let buff_entity = entry.get_mut();
            buff_entity.shoot(BuffShooter::MergedReset(buff_data), ctx);
        }
        indexmap::map::Entry::Vacant(entry) => {
            let buff_changer = buff_logic.mount_buff(&buff_data, ctx);

            let buff_entity = BuffEntity::new_from(buff_data, buff_changer);
            entry.insert(buff_entity);
        }
    }
}

pub fn rm_buff<const SORTED: bool, S: FixedName, Ctx>(
    ctx: &mut Ctx,
    buffs: &mut BuffCollection<SORTED, S, Ctx>,
    buff_id: EffId<S>,
) {
    if let Some(removed_buff) = buffs.remove(&buff_id) {
        removed_buff.unmount(ctx);
    }
}

pub fn tick_buff_timer<const SORTED: bool, S: FixedName, Ctx>(
    delta: f64,
    buffs: &mut BuffCollection<SORTED, S, Ctx>,
) {
    for buff_entity in buffs.values_mut() {
        buff_entity.trigger.tick(delta);
    }
}

pub fn trigger_shootable_buff<const SORTED: bool, S: FixedName, Ctx>(
    ctx: &mut Ctx,
    buffs: &mut BuffCollection<SORTED, S, Ctx>,
) {
    for buff_entity in buffs.values_mut() {
        if buff_entity.trigger.try_trigger_once(()) {
            buff_entity.shoot(BuffShooter::TimeTrigger, ctx);
        }
    }
}

pub fn rm_completed_buff<const SORTED: bool, S: FixedName, Ctx>(
    ctx: &mut Ctx,
    buffs: &mut BuffCollection<SORTED, S, Ctx>,
) {
    let removed_buffs =
        buffs.remove_if(|_buff_key, buff_entity| buff_entity.trigger.is_completed(()));

    for (_buff_key, removed_buff) in removed_buffs {
        removed_buff.unmount(ctx);
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        base_lib::{
            cores::timers::{tick_trigger::FewShotTickTrigger, tiny_timer::TimerControl},
            eff_attr::effects::Effect,
        },
        common_impl::buffs::{
            buff_definition::BuffMeta,
            buff_runtimes::{BuffChangerFn, BuffRuntime},
            buff_triggers::BuffTrigger,
        },
    };

    use super::*;

    struct WorldCtx {
        name: String,
        sum: f64,
    }

    impl Default for WorldCtx {
        fn default() -> Self {
            Self {
                name: "origin_world".to_string(),
                sum: 0.0,
            }
        }
    }

    /// 效果来源
    const FROM_NAME: &str = "from_name";
    /// 效果名称
    const EFFECT_NAME: &str = "effect_name";
    /// 最多触发 5 次，而后过期
    const MAX_TRIGGER_TIMES: u32 = 5;
    /// 最大堆叠层数
    const MAX_STACK: u32 = 5;

    /// - 周期 1s 触发一次
    /// - 基础效果值 1.0
    /// - 基础堆叠层数 1
    fn new_buff_data() -> BuffData<true, String> {
        BuffData {
            trigger: BuffTrigger::FewShot(FewShotTickTrigger::new(1.0, MAX_TRIGGER_TIMES)),
            meta: BuffMeta {
                eff: Effect::new(FROM_NAME.to_string(), EFFECT_NAME.to_string(), 1.0),
                stack: 1,
                max_stack: MAX_STACK,
            },
        }
    }

    /// 测试用的 Buff 逻辑
    ///
    /// - 挂载逻辑：将世界命名为效果名称
    /// - 合并逻辑：重置计时、堆叠层数
    /// - 触发逻辑：世界统计累加
    /// - 卸载逻辑：回退闭包里保存的世界名称
    ///   - 实际项目中不能这么暴力，因为不同类的 buff 若有相同操作，则不同的挂载卸载顺序会引发一致性问题
    ///   - 同类 buff 无此问题，因为合并 buff 不会触发挂载逻辑
    struct TestBuffLogic;

    impl BuffLogic<true, String, WorldCtx> for TestBuffLogic {
        fn mount_buff(
            &self,
            data: &BuffData<true, String>,
            ctx: &mut WorldCtx,
        ) -> BuffRuntime<true, String, WorldCtx> {
            // 挂载逻辑
            let new_world_name = data.meta.eff.get_effect_name().clone();
            let world_name = std::mem::replace(&mut ctx.name, new_world_name);

            BuffChangerFn::create(
                |origin, shooter, context: &mut WorldCtx| match shooter {
                    // 合并逻辑
                    BuffShooter::MergedReset(buff_data) => {
                        origin.trigger.reset(());
                        origin.meta.add_stack(&buff_data.meta);
                    }
                    // 触发逻辑
                    BuffShooter::TimeTrigger => {
                        context.sum += origin.meta.eff.get_effect_value() * origin.meta.stack as f64
                    }
                },
                move |_buff_data, context| {
                    // 卸载逻辑
                    context.name = world_name;
                },
            )
        }
    }

    #[test]
    fn test_add_rm() {
        let mut ctx = WorldCtx::default();
        let buffs = &mut BuffCollection::new();
        let buff_data: BuffData<true, String> = new_buff_data();

        add_buff(&mut ctx, buffs, buff_data.clone(), &TestBuffLogic);
        assert_eq!(ctx.name, EFFECT_NAME);

        let buff_entity = buffs.get(&buff_data.meta.gen_id()).unwrap();
        assert_eq!(buff_entity.buff_meta.stack, 1);
        assert_eq!(buff_entity.buff_meta.eff.get_effect_value(), 1.0);

        // 强制删除

        rm_buff(&mut ctx, buffs, buff_data.meta.gen_id());
        assert!(buffs.get(&buff_data.meta.gen_id()).is_none());
        assert_eq!(ctx.name, WorldCtx::default().name);
    }

    #[test]
    fn test_add_merge() {
        let mut ctx = WorldCtx::default();
        let buffs = &mut BuffCollection::new();
        let buff_data: BuffData<true, String> = new_buff_data();

        add_buff(&mut ctx, buffs, buff_data.clone(), &TestBuffLogic);
        let buff_entity = buffs.get(&buff_data.meta.gen_id()).unwrap();
        assert_eq!(buff_entity.buff_meta.stack, 1);
        assert_eq!(buff_entity.buff_meta.eff.get_effect_value(), 1.0);

        add_buff(&mut ctx, buffs, buff_data.clone(), &TestBuffLogic);
        let buff_entity = buffs.get(&buff_data.meta.gen_id()).unwrap();
        assert_eq!(buff_entity.buff_meta.stack, 2);
        assert_eq!(buff_entity.buff_meta.eff.get_effect_value(), 1.0);
    }

    #[test]
    fn test_tick_trigger() {
        let mut ctx = WorldCtx::default();
        let buffs = &mut BuffCollection::new();
        let buff_data: BuffData<true, String> = new_buff_data();

        let mut current_value = 0.0;

        // 一层 buff
        add_buff(&mut ctx, buffs, buff_data.clone(), &TestBuffLogic);

        for (delta_time, delta_value) in [(0.5, 0.0), (1.0, 1.0), (1.0, 1.0)] {
            tick_buff_timer(delta_time, buffs);
            trigger_shootable_buff(&mut ctx, buffs);
            rm_completed_buff(&mut ctx, buffs);

            current_value += delta_value;
            assert_eq!(ctx.sum, current_value);
        }

        // 两层 buff
        add_buff(&mut ctx, buffs, buff_data.clone(), &TestBuffLogic);

        for (delta_time, delta_value) in [(1.0, 2.0), (1.0, 2.0)] {
            tick_buff_timer(delta_time, buffs);
            trigger_shootable_buff(&mut ctx, buffs);
            rm_completed_buff(&mut ctx, buffs);

            current_value += delta_value;
            assert_eq!(ctx.sum, current_value);
        }

        // 三层 buff
        add_buff(&mut ctx, buffs, buff_data.clone(), &TestBuffLogic);

        for (delta_time, delta_value) in [(1.0, 3.0), (1.0, 3.0)] {
            tick_buff_timer(delta_time, buffs);
            trigger_shootable_buff(&mut ctx, buffs);
            rm_completed_buff(&mut ctx, buffs);

            current_value += delta_value;
            assert_eq!(ctx.sum, current_value);
        }

        // 最大层数
        for _ in 0..MAX_STACK {
            add_buff(&mut ctx, buffs, buff_data.clone(), &TestBuffLogic);
        }

        for (delta_time, delta_value) in [
            (1.0, 1.0 * MAX_STACK as f64),
            (1.0, 1.0 * MAX_STACK as f64),
            (1.0, 1.0 * MAX_STACK as f64),
        ] {
            tick_buff_timer(delta_time, buffs);
            trigger_shootable_buff(&mut ctx, buffs);
            rm_completed_buff(&mut ctx, buffs);

            current_value += delta_value;
            assert_eq!(ctx.sum, current_value);
        }

        // 重置时间然后过期
        add_buff(&mut ctx, buffs, buff_data.clone(), &TestBuffLogic);

        for _ in 0..MAX_TRIGGER_TIMES {
            let delta_time = 1.0;
            let delta_value = 1.0 * MAX_STACK as f64;

            tick_buff_timer(delta_time, buffs);
            trigger_shootable_buff(&mut ctx, buffs);
            rm_completed_buff(&mut ctx, buffs);

            current_value += delta_value;
            assert_eq!(ctx.sum, current_value);
        }

        // 过期后被删除
        rm_buff(&mut ctx, buffs, buff_data.meta.gen_id());
        assert!(buffs.get(&buff_data.meta.gen_id()).is_none());

        // 过期后不再变化
        for _ in 0..3 {
            tick_buff_timer(1.0, buffs);
            trigger_shootable_buff(&mut ctx, buffs);
            rm_completed_buff(&mut ctx, buffs);

            assert_eq!(ctx.sum, current_value);
        }
    }
}
