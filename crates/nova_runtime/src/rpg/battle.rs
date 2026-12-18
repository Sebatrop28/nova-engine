use super::Party;
use bevy::prelude::Resource;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Enemy {
    pub name: String,
    pub hp: u32,
    pub attack: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BattleAction {
    Attack {
        enemy: usize,
    },
    Skill {
        enemy: usize,
        mp_cost: u32,
        damage: u32,
    },
    Item {
        item: String,
        member: usize,
        hp: u32,
        mp: u32,
    },
    Defend,
    Flee,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BattleOutcome {
    InProgress,
    Victory,
    Defeat,
    Fled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BattleError {
    Finished,
    InvalidActor,
    InvalidTarget,
    InsufficientMp,
    MissingItem,
}

/// Living party members act in party order, followed by enemies in encounter order.
/// Enemies target the first living member; successful flee ends the encounter immediately.
#[derive(Debug, Resource)]
pub struct Battle {
    enemies: Vec<Enemy>,
    actor: Option<usize>,
    defending: BTreeSet<usize>,
    outcome: BattleOutcome,
}

impl Battle {
    pub fn new(party: &Party, enemies: Vec<Enemy>) -> Self {
        let mut battle = Self {
            enemies,
            actor: None,
            defending: BTreeSet::new(),
            outcome: BattleOutcome::InProgress,
        };
        battle.check_outcome(party);
        if battle.outcome == BattleOutcome::InProgress {
            battle.actor = party.members.iter().position(|member| member.hp() > 0);
        }
        battle
    }

    pub fn outcome(&self) -> BattleOutcome {
        self.outcome
    }

    pub fn actor(&self) -> Option<usize> {
        self.actor
    }

    pub fn enemies(&self) -> &[Enemy] {
        &self.enemies
    }

    /// Uses the same party for the entire encounter; members' order must not change mid-battle.
    pub fn act(
        &mut self,
        party: &mut Party,
        action: BattleAction,
    ) -> Result<BattleOutcome, BattleError> {
        if self.outcome != BattleOutcome::InProgress {
            return Err(BattleError::Finished);
        }
        let actor = self.actor.ok_or(BattleError::InvalidActor)?;
        let member = party
            .members
            .get_mut(actor)
            .filter(|member| member.hp() > 0)
            .ok_or(BattleError::InvalidActor)?;
        match action {
            BattleAction::Attack { enemy } => {
                let target = self.live_enemy(enemy)?;
                target.hp = target.hp.saturating_sub(member.attack);
            }
            BattleAction::Skill {
                enemy,
                mp_cost,
                damage,
            } => {
                let target = self.live_enemy(enemy)?;
                if !member.spend_mp(mp_cost) {
                    return Err(BattleError::InsufficientMp);
                }
                target.hp = target.hp.saturating_sub(damage);
            }
            BattleAction::Item {
                item,
                member,
                hp,
                mp,
            } => {
                let target = party
                    .members
                    .get_mut(member)
                    .ok_or(BattleError::InvalidTarget)?;
                if !party.inventory.remove(&item, 1) {
                    return Err(BattleError::MissingItem);
                }
                target.heal(hp, mp);
            }
            BattleAction::Defend => {
                self.defending.insert(actor);
            }
            BattleAction::Flee => {
                self.outcome = BattleOutcome::Fled;
                self.actor = None;
                return Ok(self.outcome);
            }
        }
        self.check_outcome(party);
        if self.outcome == BattleOutcome::InProgress {
            self.actor = party
                .members
                .iter()
                .enumerate()
                .skip(actor + 1)
                .find_map(|(index, member)| (member.hp() > 0).then_some(index));
            if self.actor.is_none() {
                self.enemy_turns(party);
                self.check_outcome(party);
            }
        }
        Ok(self.outcome)
    }

    fn live_enemy(&mut self, index: usize) -> Result<&mut Enemy, BattleError> {
        self.enemies
            .get_mut(index)
            .filter(|enemy| enemy.hp > 0)
            .ok_or(BattleError::InvalidTarget)
    }

    fn enemy_turns(&mut self, party: &mut Party) {
        for enemy in self.enemies.iter().filter(|enemy| enemy.hp > 0) {
            let Some((index, target)) = party
                .members
                .iter_mut()
                .enumerate()
                .find(|(_, member)| member.hp() > 0)
            else {
                break;
            };
            target.damage(if self.defending.contains(&index) {
                enemy.attack.div_ceil(2)
            } else {
                enemy.attack
            });
        }
        self.defending.clear();
        self.actor = party.members.iter().position(|member| member.hp() > 0);
    }

    fn check_outcome(&mut self, party: &Party) {
        if party.members.iter().all(|member| member.hp() == 0) {
            self.outcome = BattleOutcome::Defeat;
        } else if self.enemies.iter().all(|enemy| enemy.hp == 0) {
            self.outcome = BattleOutcome::Victory;
        }
        if self.outcome != BattleOutcome::InProgress {
            self.actor = None;
        }
    }
}
