# User Stories and Acceptance Criteria

## Scope

Mario Chat targets small and medium-sized online communities that need persistent text conversations, private spaces and basic moderation. The MVP focuses on authenticated community messaging. Voice, video, attachments and guaranteed event delivery are outside the delivered scope.

The following acceptance criteria are manual test scenarios, not claims that all tests have passed. Roles are enforced by the backend, not merely by hiding UI controls.

| ID | User story | Acceptance criteria | Implementation status |
|---|---|---|---|
| US-01 | As a visitor, I want to register with a username and avatar. | A valid registration creates an account; duplicate or invalid input is rejected. | Implemented |
| US-02 | As a registered user, I want to sign in and maintain my session. | Valid credentials grant access; invalid credentials are rejected; an expired access token can be refreshed. | Implemented, refresh failure handling partial |
| US-03 | As a user, I want to see recognizable profiles. | My profile displays my username and avatar; other members and message authors display public profile data without exposing email addresses. | Implemented; cached profiles can become stale |
| US-04 | As a user, I want to discover and join a public community. | Public communities appear in the directory; joining grants membership and access to allowed channels. | Implemented |
| US-05 | As an owner, I want to create a private community and invite users. | A private community is not in the public directory; an invited user can join with a valid code and find it after signing in again. | Implemented |
| US-06 | As an owner, I want to manage community settings and member roles. | Owners can update their community and assign permitted roles; ordinary members cannot perform owner-only operations. | Implemented |
| US-07 | As a moderator, I want to manage channels and moderate conversations. | A moderator can manage allowed channels and delete messages where permitted; restricted channels are inaccessible to ordinary members. | Implemented |
| US-08 | As a member, I want to leave a community. | Leaving removes membership; subsequent protected requests fail unless the user rejoins; an owner cannot leave without resolving ownership. | Implemented; live subscription revocation needs hardening |
| US-09 | As a member, I want to send and read messages. | Valid text is persisted; history is returned only to authorized users; messages remain after a page refresh. | Implemented |
| US-10 | As a participant, I want incoming messages and deletions to appear without refreshing. | Two authenticated sessions subscribed to the same channel see changes while their sockets are connected. | Implemented, best-effort delivery |
| US-11 | As an author, I want to delete my messages. | A permitted delete hides the message from history; another ordinary member cannot delete it. | Implemented |
| US-12 | As a member, I want to see who is online or typing. | Typing is visible in the selected channel; presence is refreshed approximately every ten seconds and eventually reflects disconnection. | Implemented with eventual consistency |
| US-13 | As a member, I want to know which channels have unread messages. | Unread counters reflect messages after the last read position; read state cannot move backwards. | Implemented |
| US-14 | As a member, I want to load earlier pages of messages. | Loading an older page preserves the current messages and avoids duplicates. | API implemented; UI not implemented |
| US-15 | As a user, I want to continue after a network interruption. | The client reconnects, reauthenticates, resubscribes and reconciles missed messages. | Designed; automatic recovery not implemented |
| US-16 | As a user, I want accessible, responsive and themeable screens. | Chat navigation remains usable on mobile; keyboard navigation and focus work; users can switch between light and dark themes. | Partial; mobile chat, accessibility and theme support require work |
| US-17 | As an operator, I want reproducible deployment and diagnostics. | A fresh checkout can be configured from the README; health checks and logs expose service failures. | Local deployment implemented; fresh-install test and production observability pending |

## Traceability

- US-01–03: [Auth specification](../specifications/auth-service.md), [Frontend specification](../specifications/frontend.md).
- US-04–08: [Community specification](../specifications/community-service.md).
- US-09–14: [Chat specification](../specifications/chat-service.md), [Realtime architecture](../architecture/temps-reel.md).
- US-15–17: [Implementation plan](../plans/plan-implementation.md), [Operations guide](../ops/exploitation-locale.md).

Implementation status is based on the submitted source snapshot. Run the acceptance scenarios with two separate accounts before reporting them as passed.
