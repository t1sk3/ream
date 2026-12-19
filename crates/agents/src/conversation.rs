use crate::protocol::{
    ContentBlock, ContentChunk, PlanEntry, SessionUpdate, ToolCall, ToolCallId, ToolCallStatus,
    ToolCallUpdate,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    User(String),
    Agent(String),
    /// What the agent says to itself.
    Thought(String),
    Tool(Box<ToolCall>),
    /// Something Rustex has to say, such as that the agent stopped.
    Note(String),
}

/// What was said and done, put together from the agent's small updates.
#[derive(Debug, Default)]
pub struct Conversation {
    pub entries: Vec<Entry>,
    /// The agent's current to-do list.
    pub plan: Vec<PlanEntry>,
}

impl Conversation {
    pub fn apply(&mut self, update: SessionUpdate) {
        match update {
            SessionUpdate::AgentMessageChunk(chunk) => {
                let text = text_of(chunk);
                if let Some(Entry::Agent(last)) = self.entries.last_mut() {
                    last.push_str(&text);
                } else if !text.is_empty() {
                    self.entries.push(Entry::Agent(text));
                }
            }
            // Links to files that came along are not worth showing.
            SessionUpdate::UserMessageChunk(chunk) => {
                let ContentBlock::Text(text) = chunk.content else {
                    return;
                };
                if let Some(Entry::User(last)) = self.entries.last_mut() {
                    last.push_str(&text.text);
                } else if !text.text.is_empty() {
                    self.entries.push(Entry::User(text.text));
                }
            }
            SessionUpdate::AgentThoughtChunk(chunk) => {
                let text = text_of(chunk);
                if let Some(Entry::Thought(last)) = self.entries.last_mut() {
                    last.push_str(&text);
                } else if !text.is_empty() {
                    self.entries.push(Entry::Thought(text));
                }
            }
            SessionUpdate::ToolCall(call) => {
                // Some agents announce a call twice instead of updating it.
                match self.tool_mut(&call.tool_call_id) {
                    Some(known) => *known = call,
                    None => self.entries.push(Entry::Tool(Box::new(call))),
                }
            }
            SessionUpdate::ToolCallUpdate(update) => self.update_tool(update),
            SessionUpdate::Plan(plan) => self.plan = plan.entries,
            // Modes, commands, usage and other things without a place yet.
            _ => {}
        }
    }

    pub fn update_tool(&mut self, update: ToolCallUpdate) {
        if let Some(known) = self.tool_mut(&update.tool_call_id) {
            known.update(update.fields);
        } else if let Ok(call) = ToolCall::try_from(update) {
            self.entries.push(Entry::Tool(Box::new(call)));
        }
    }

    /// The agent's turn is over, so nothing can still be running.
    pub fn finish(&mut self) {
        for entry in &mut self.entries {
            if let Entry::Tool(call) = entry
                && matches!(
                    call.status,
                    ToolCallStatus::Pending | ToolCallStatus::InProgress
                )
            {
                call.status = ToolCallStatus::Failed;
            }
        }
    }

    pub fn tool(&self, id: &ToolCallId) -> Option<&ToolCall> {
        self.entries.iter().rev().find_map(|entry| match entry {
            Entry::Tool(call) if &call.tool_call_id == id => Some(&**call),
            _ => None,
        })
    }

    fn tool_mut(&mut self, id: &ToolCallId) -> Option<&mut ToolCall> {
        self.entries.iter_mut().rev().find_map(|entry| match entry {
            Entry::Tool(call) if &call.tool_call_id == id => Some(&mut **call),
            _ => None,
        })
    }
}

fn text_of(chunk: ContentChunk) -> String {
    match chunk.content {
        ContentBlock::Text(text) => text.text,
        ContentBlock::ResourceLink(link) => format!("[{}]({})", link.name, link.uri),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn apply(conversation: &mut Conversation, update: Value) {
        conversation.apply(serde_json::from_value(update).unwrap());
    }

    #[test]
    fn puts_updates_together() {
        let mut conversation = Conversation::default();
        let text = |kind: &str, text: &str| json!({ "sessionUpdate": kind, "content": { "type": "text", "text": text } });
        for update in [
            text("agent_thought_chunk", "hm"),
            text("agent_message_chunk", "Let me "),
            text("agent_message_chunk", "look."),
            json!({ "sessionUpdate": "tool_call", "toolCallId": "1", "title": "Read a.tex",
                "kind": "read", "status": "pending" }),
            json!({ "sessionUpdate": "tool_call_update", "toolCallId": "1",
                "status": "completed" }),
            text("agent_message_chunk", "Done."),
            json!({ "sessionUpdate": "plan", "entries": [
                { "content": "Fix it", "priority": "high", "status": "pending" }] }),
            json!({ "sessionUpdate": "tool_call", "toolCallId": "2", "title": "Run" }),
        ] {
            apply(&mut conversation, update);
        }
        conversation.finish();
        let summary: Vec<_> = conversation
            .entries
            .iter()
            .map(|entry| match entry {
                Entry::Tool(call) => format!("{} {:?}", call.title, call.status),
                Entry::Agent(text) | Entry::Thought(text) => text.clone(),
                _ => panic!("unexpected"),
            })
            .collect();
        assert_eq!(
            summary,
            [
                "hm",
                "Let me look.",
                "Read a.tex Completed",
                "Done.",
                "Run Failed"
            ]
        );
        assert_eq!(conversation.plan.len(), 1);
    }
}
