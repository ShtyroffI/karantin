//! The tool in the hand of the player and what is half drawn with it.

use game::{Plan, Refusal, Tool};
use glam::Vec2;
use sim::defences::Edge;

use crate::pointer::Pointer;

/// A click this near to the first corner closes the zone, in points.
const CLOSING_POINTS: f32 = 12.0;
/// A gate follows walls this near to the cursor, and they are sold from as far, in points.
pub const WALL_REACH_POINTS: f32 = 15.0;
/// Two clicks closer than this make no wall, in metres.
const SHORTEST_WALL: f32 = 1.0;

#[derive(Default)]
pub struct Builder {
    tool: Option<Tool>,
    /// Corners of the zone being drawn.
    corners: Vec<Vec2>,
    /// The first end of the wall being drawn.
    wall_start: Option<Vec2>,
}

impl Builder {
    pub fn tool(&self) -> Option<Tool> {
        self.tool
    }

    pub fn corners(&self) -> &[Vec2] {
        &self.corners
    }

    pub fn wall_start(&self) -> Option<Vec2> {
        self.wall_start
    }

    /// Tells whether a click here would close the zone.
    pub fn closes_at(&self, pointer: &Pointer) -> bool {
        let is_near =
            |first: &Vec2| first.distance(pointer.ground) <= pointer.reach(CLOSING_POINTS);
        self.tool == Some(Tool::Zone) && self.corners.first().is_some_and(is_near)
    }

    /// Takes the tool, or puts it away when it is in the hand already.
    pub fn pick(&mut self, tool: Tool) {
        let is_held = self.tool == Some(tool);
        self.put_away();
        self.tool = (!is_held).then_some(tool);
    }

    pub fn put_away(&mut self) {
        *self = Self::default();
    }

    /// The right click: removes the last corner of a zone, otherwise puts the tool away.
    pub fn step_back(&mut self) {
        if self.corners.pop().is_none() {
            self.put_away();
        }
    }

    /// A left click in the preparation. `true` when something has been built.
    pub fn build(&mut self, plan: &mut Plan, pointer: &Pointer) -> Result<bool, Refusal> {
        match self.tool {
            None => Ok(false),
            Some(Tool::Troop(kind)) => match pointer.house {
                Some(house) => plan.add_troop(kind, house).map(|()| true),
                None => Ok(false),
            },
            Some(Tool::Zone) => self.draw_zone(plan, pointer),
            Some(Tool::Wall) => self.draw_wall(plan, pointer.ground),
            Some(Tool::Gate) => {
                let place = plan.gate_place(pointer.ground, pointer.reach(WALL_REACH_POINTS))?;
                plan.add_gate(place).map(|()| true)
            }
        }
    }

    /// Builds the drawn zone. A refused zone stays drawn.
    pub fn close_zone(&mut self, plan: &mut Plan) -> Result<bool, Refusal> {
        if self.corners.is_empty() {
            return Ok(false);
        }
        plan.add_zone(&self.corners)?;
        self.corners.clear();
        Ok(true)
    }

    fn draw_zone(&mut self, plan: &mut Plan, pointer: &Pointer) -> Result<bool, Refusal> {
        if self.closes_at(pointer) {
            return self.close_zone(plan);
        }
        plan.check_corner(&self.corners, pointer.ground)?;
        self.corners.push(pointer.ground);
        Ok(false)
    }

    fn draw_wall(&mut self, plan: &mut Plan, end: Vec2) -> Result<bool, Refusal> {
        let Some(start) = self.wall_start else {
            plan.check_corner(&[], end)?;
            self.wall_start = Some(end);
            return Ok(false);
        };
        if start.distance(end) < SHORTEST_WALL {
            return Ok(false);
        }
        plan.add_wall(Edge { start, end })?;
        self.wall_start = None;
        Ok(true)
    }
}
