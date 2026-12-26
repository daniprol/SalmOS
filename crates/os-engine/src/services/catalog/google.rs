//! What SalmOS can do with Google Calendar and Gmail. The person signs in at Google, which asks only for
//! the rights that the switched on tools need.

use os_core::{OAuth, Service, SignIn};

use super::tool;

pub fn calendar() -> Service {
    const EVENTS: &str = "calendar.events.readonly";
    let reads = |name, arguments, about, scope| {
        tool("google_calendar", name, arguments, about, true, scope)
    };
    let changes = |name, arguments, about| {
        tool("google_calendar", name, arguments, about, false, "calendar.events")
    };
    Service {
        id: "google_calendar".into(),
        name: "Google Calendar".into(),
        about: "Your events, and when you are free".into(),
        address: "https://calendarmcp.googleapis.com/mcp/v1".into(),
        sign_in: SignIn::Browser(google()),
        headers: Vec::new(),
        in_header: Vec::new(),
        tools: vec![
            reads(
                "list_events",
                "startTime?, endTime?, timeZone?, calendarId?, fullText?, orderBy?: startTime, \
                 pageSize?, pageToken?",
                "Your events in a time. Times are local, such as `2026-04-30T10:00:00`. Without them, \
                 the next 7 days",
                EVENTS,
            ),
            reads("search_events", "query, pageSize?, pageToken?", "Finds events by words", EVENTS),
            reads("get_event", "eventId, calendarId?", "One event", EVENTS),
            reads(
                "list_calendars",
                "pageSize?, pageToken?",
                "Your calendars",
                "calendar.calendarlist.readonly",
            ),
            reads(
                "suggest_time",
                "attendeeEmails: [text], startTime, endTime, durationMinutes?, timeZone?",
                "When everybody is free",
                "calendar.events.freebusy",
            ),
            changes(
                "create_event",
                "summary, startTime, endTime, allDay?: true|false, timeZone?, location?, description?, \
                 attendees?: [{ email }], addGoogleMeetUrl?: true|false, calendarId?, \
                 notificationLevel?: NONE|EXTERNAL_ONLY|ALL",
                "Makes an event, and invites people to it",
            ),
            changes(
                "update_event",
                "eventId, summary?, startTime?, endTime?, timeZone?, location?, description?, \
                 addedAttendees?: [{ email }], removedAttendeeEmails?: [text], calendarId?, \
                 notificationLevel?: NONE|EXTERNAL_ONLY|ALL",
                "Changes an event",
            ),
            changes(
                "respond_to_event",
                "eventId, responseStatus: accepted|declined|tentative, responseComment?, calendarId?",
                "Answers an invitation",
            ),
            changes(
                "delete_event",
                "eventId, calendarId?, notificationLevel?: NONE|EXTERNAL_ONLY|ALL",
                "Deletes an event",
            ),
        ],
    }
}

pub fn gmail() -> Service {
    let reads =
        |name, arguments, about| tool("gmail", name, arguments, about, true, "gmail.readonly");
    let changes =
        |name, arguments, about, scope| tool("gmail", name, arguments, about, false, scope);
    Service {
        id: "gmail".into(),
        name: "Gmail".into(),
        about: "Your mail".into(),
        address: "https://gmailmcp.googleapis.com/mcp/v1".into(),
        sign_in: SignIn::Browser(google()),
        headers: Vec::new(),
        in_header: Vec::new(),
        tools: vec![
            reads(
                "search_threads",
                "query?, pageSize?, pageToken?",
                "Finds mails in the way of Gmail, such as `is:unread newer_than:2d` or `from:ana`",
            ),
            reads("get_thread", "threadId", "All mails of a conversation"),
            reads("get_message", "messageId", "One mail"),
            reads("list_labels", "", "Your labels"),
            reads("list_drafts", "query?, pageSize?, pageToken?", "Your drafts"),
            changes(
                "create_draft",
                "to: [text], cc?: [text], bcc?: [text], subject?, body, replyToMessageId?",
                "Writes a draft that you can send yourself",
                "gmail.compose",
            ),
            changes(
                "send_message",
                "to: [text], cc?: [text], bcc?: [text], subject, body",
                "Sends a new mail",
                "gmail.compose",
            ),
            changes(
                "reply",
                "messageId, body, replyAll?: true|false, cc?: [text]",
                "Answers a mail",
                "gmail.compose",
            ),
            changes(
                "label_thread",
                "threadId, labelIds: [text]",
                "Adds labels to a conversation, such as `STARRED`",
                "gmail.modify",
            ),
            changes(
                "unlabel_thread",
                "threadId, labelIds: [text]",
                "Removes labels, such as `UNREAD`, or `INBOX` to archive",
                "gmail.modify",
            ),
            changes(
                "trash_thread",
                "threadId",
                "Moves a conversation to the trash of Gmail",
                "gmail.modify",
            ),
        ],
    }
}

fn google() -> OAuth {
    OAuth {
        client: "service.google".into(),
        client_page: "console.cloud.google.com/auth/clients".into(),
        authorize: "https://accounts.google.com/o/oauth2/v2/auth".into(),
        token: "https://oauth2.googleapis.com/token".into(),
    }
}
