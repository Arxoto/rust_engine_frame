use crate::base_lib::cores::{
    design_patterns::DependCtx,
    timers::{
        tick_trigger::{FewShotTickTrigger, InfiniteTickTrigger},
        tiny_timer::{CyclicalTrigger, Tickable, TimerControl, TimerProgress, TimerView},
    },
};

/// 计时触发器
#[derive(Debug, Clone)]
pub enum BuffTrigger {
    Inf(InfiniteTickTrigger),
    FewShot(FewShotTickTrigger),
}

impl Tickable for BuffTrigger {
    fn tick(&mut self, delta: crate::base_lib::cores::unify_types::time_type::T) {
        match self {
            BuffTrigger::Inf(trigger) => trigger.tick(delta),
            BuffTrigger::FewShot(trigger) => trigger.tick(delta),
        }
    }
}

impl DependCtx for BuffTrigger {
    type Ctx<'a> = ();
}

impl TimerProgress for BuffTrigger {
    fn elapsed(&self, ctx: Self::Ctx<'_>) -> crate::base_lib::cores::unify_types::time_type::T {
        match self {
            BuffTrigger::Inf(trigger) => trigger.elapsed(ctx),
            BuffTrigger::FewShot(trigger) => trigger.elapsed(ctx),
        }
    }

    fn remaining(&self, ctx: Self::Ctx<'_>) -> crate::base_lib::cores::unify_types::time_type::T {
        match self {
            BuffTrigger::Inf(trigger) => trigger.remaining(ctx),
            BuffTrigger::FewShot(trigger) => trigger.remaining(ctx),
        }
    }

    fn duration(&self, ctx: Self::Ctx<'_>) -> crate::base_lib::cores::unify_types::time_type::T {
        match self {
            BuffTrigger::Inf(trigger) => trigger.duration(ctx),
            BuffTrigger::FewShot(trigger) => trigger.duration(ctx),
        }
    }

    fn progress(&self, ctx: Self::Ctx<'_>) -> f64 {
        match self {
            BuffTrigger::Inf(trigger) => trigger.progress(ctx),
            BuffTrigger::FewShot(trigger) => trigger.progress(ctx),
        }
    }
}

impl TimerView for BuffTrigger {
    fn is_completed(&self, ctx: Self::Ctx<'_>) -> bool {
        match self {
            BuffTrigger::Inf(trigger) => trigger.is_completed(ctx),
            BuffTrigger::FewShot(trigger) => trigger.is_completed(ctx),
        }
    }
}

impl TimerControl for BuffTrigger {
    fn reset(&mut self, ctx: Self::Ctx<'_>) {
        match self {
            BuffTrigger::Inf(trigger) => trigger.reset(ctx),
            BuffTrigger::FewShot(trigger) => trigger.reset(ctx),
        }
    }

    fn complete(&mut self, ctx: Self::Ctx<'_>) {
        match self {
            BuffTrigger::Inf(trigger) => trigger.complete(ctx),
            BuffTrigger::FewShot(trigger) => trigger.complete(ctx),
        }
    }
}

impl CyclicalTrigger for BuffTrigger {
    fn try_trigger_once(&mut self, ctx: Self::Ctx<'_>) -> bool {
        match self {
            BuffTrigger::Inf(trigger) => trigger.try_trigger_once(ctx),
            BuffTrigger::FewShot(trigger) => trigger.try_trigger_once(ctx),
        }
    }
}
