import {Component, computed, DestroyRef, effect, inject, OnDestroy, OnInit, signal, untracked} from '@angular/core';
import {HttpErrorResponse} from '@angular/common/http';
import {firstValueFrom, finalize} from 'rxjs';
import {AuthService} from '../../core/services/auth.service';
import {ChatService} from '../../core/services/chat.service';
import {CommunityService} from '../../core/services/community.service';
import {
    Channel,
    Community,
    CommunityRole,
    CreateChannelRequest,
    CreateCommunityRequest,
    Member
} from '../../core/models/community.model';
import {Message, UpdateChannelRequest, UpdateCommunityRequest} from '../../core/models/chat.model';
import {takeUntilDestroyed} from '@angular/core/rxjs-interop';
import {PresenceStatus, RealtimeEvent, RealtimeService} from '../../core/services/realtime.service';
import {CommunitySidebarComponent} from './components/community-sidebar/community-sidebar.component';
import {ChannelSidebarComponent} from './components/channel-sidebar/channel-sidebar.component';
import {UserPanelComponent} from './components/user-panel/user-panel.component';
import {MessageListComponent} from './components/message-list/message-list.component';
import {MessageInputComponent} from './components/message-input/message-input.component';
import {CommunityInviteComponent} from "./components/community-invite/community-invite.component";
import {CommunitySettingsComponent} from "./components/community-settings/community-settings.component";
import {ChannelSettingsComponent} from "./components/channel-settings/channel-settings.component";
import {MemberListComponent} from "./components/member-list/member-list.component";
import {UserProfile} from '../../core/models/auth.model';

@Component({
    selector: 'app-chat',
    standalone: true,
    imports: [
        CommunitySidebarComponent,
        ChannelSidebarComponent,
        UserPanelComponent,
        MessageListComponent,
        MessageInputComponent,
        CommunityInviteComponent,
        CommunitySettingsComponent,
        ChannelSettingsComponent,
        MemberListComponent,
    ],
    templateUrl: './chat.component.html',
    styleUrl: './chat.component.css',
})
export class ChatComponent implements OnInit, OnDestroy {
    readonly authService = inject(AuthService);
    private readonly chatService = inject(ChatService);
    private readonly communityService = inject(CommunityService);

    readonly communities = signal<Community[]>([]);
    readonly channels = signal<Channel[]>([]);
    readonly messages = signal<Message[]>([]);
    readonly members = signal<Member[]>([]);

    readonly selectedCommunity = signal<Community | null>(null);
    readonly selectedChannel = signal<Channel | null>(null);

    readonly loading = signal(false);
    readonly sending = signal(false);
    readonly canJoin = signal(false);
    readonly errorMessage = signal('');

    private communityRequest = 0;
    private historyRequest = 0;

    readonly realtimeService = inject(RealtimeService);
    private readonly destroyRef = inject(DestroyRef);
    private pendingEvents: RealtimeEvent[] = [];

    readonly typingUsers = signal<string[]>([]);

    private readonly typingTimers = new Map<string, number>();
    private lastTypingSent = 0;

    readonly typingText = computed(() => {
        const users = this.typingUsers().map(id => this.getAuthorName(id));
        if (users.length === 0) return '';
        if (users.length === 1) return `${users[0]} is typing...`;
        if (users.length === 2) return `${users.join(' and ')} are typing...`;
        return 'Several users are typing...';
    });

    //Clear typing indicators when leaving a channel
    private clearTypingUsers(): void {
        for (const timer of this.typingTimers.values()) {
            window.clearTimeout(timer);
        }

        this.typingTimers.clear();
        this.typingUsers.set([]);
        this.lastTypingSent = 0;
    }

    readonly unreadCounts = signal<Record<string, number>>({});
    private unreadTimer: number | null = null;
    private unreadRequest = 0;

    communityFormOpen = signal(false);
    readonly creatingCommunity = signal(false);
    readonly communityCreationError = signal('');

    channelFormOpen = signal(false);
    readonly creatingChannel = signal(false);
    readonly channelCreationError = signal('');
    messageContent = '';

    //Retrieve the current user's role
    readonly currentRole = computed(() =>
        this.members().find(member =>
            member.user_id === this.authService.currentUser()?.id
        )?.role
    );

    //Check moderation permissions
    readonly canModerate = computed(() =>
        this.currentRole() === 'owner' || this.currentRole() === 'moderator'
    );

    //Check message creation permissions
    readonly canPost = computed(() =>
        this.selectedChannel() !== null &&
        (this.selectedChannel()?.channel_type === 'discussion' || this.canModerate())
    );

    //Community invitations
    joinFormOpen = signal(false);
    readonly joiningCommunity = signal(false);
    readonly communityJoinError = signal('');

    //Invitation management
    readonly generatingInvite = signal(false);
    readonly inviteError = signal('');

    //Community settings
    communitySettingsOpen = signal(false);
    readonly savingCommunity = signal(false);
    readonly communitySettingsError = signal('');

    //Check community ownership
    readonly isOwner = computed(() => this.currentRole() === 'owner');

    //Channel settings
    channelSettingsOpen = signal(false);
    readonly savingChannel = signal(false);
    readonly channelSettingsError = signal('');

    //Member management
    readonly savingMember = signal(false);
    readonly memberError = signal('');

    //Community member presence
    readonly presences = signal<Record<string, PresenceStatus>>({});

    readonly membersSidebarOpen = signal(true);

    //Public user profile cache
    readonly userProfiles = signal<Record<string, UserProfile>>({});
    private readonly pendingProfiles = new Set<string>();

    //Retrieve missing user profiles
    private readonly profileEffect = effect(() => {
        const userIds = new Set([
            ...this.members().map(member => member.user_id),
            ...this.messages().map(message => message.author_id),
            ...this.typingUsers(),
        ]);

        untracked(() => this.loadUserProfiles(userIds));
    });

    private presenceRequest = 0;

    ngOnInit(): void {
        //Listen for realtime events
        this.realtimeService.events$
            .pipe(takeUntilDestroyed(this.destroyRef))
            .subscribe(event => this.handleRealtimeEvent(event));
        //Connect to the realtime server
        this.realtimeService.connect();
        void this.loadCommunities();
        //Refresh unread message counters every ten seconds
        //Refresh unread counters and member presences
        this.unreadTimer = window.setInterval(() => {
            void this.refreshUnreadCounts();
            void this.refreshPresences();
        }, 10000);
    }

    ngOnDestroy(): void {
        this.clearTypingUsers();
        this.realtimeService.disconnect();
        //Stop unread message polling
        if (this.unreadTimer !== null) {
            window.clearInterval(this.unreadTimer);
        }
        ++this.unreadRequest;
        ++this.presenceRequest;
    }

    //Retrieve joined and public communities
    async loadCommunities(): Promise<void> {
        try {
            const [myCommunities, directory] = await Promise.all([
                firstValueFrom(this.communityService.getMyCommunities()),
                firstValueFrom(this.communityService.getCommunities())
            ]);

            //Merge communities without duplicates
            const communities = new Map<string, Community>();

            for (const community of myCommunities) {
                communities.set(community.id, community);
            }

            for (const community of directory.items) {
                if (!communities.has(community.id)) {
                    communities.set(community.id, community);
                }
            }

            const items = [...communities.values()];
            this.communities.set(items);

            if (items.length > 0) {
                await this.selectCommunity(items[0]);
            } else {
                ++this.communityRequest;
                ++this.historyRequest;
                ++this.unreadRequest;

                this.realtimeService.watchChannel(null);
                this.clearTypingUsers();
                this.pendingEvents = [];

                this.selectedCommunity.set(null);
                this.selectedChannel.set(null);
                this.channels.set([]);
                this.messages.set([]);
                this.members.set([]);
                this.presences.set({});
                this.unreadCounts.set({});
                this.canJoin.set(false);
                this.loading.set(false);
                this.messageContent = '';
            }
        } catch {
            this.errorMessage.set('Unable to load communities.');
        }
    }

    //Select a community and retrieve its channels
    async selectCommunity(community: Community): Promise<void> {
        this.presences.set({});

        this.memberError.set('');

        //Reset channel settings
        this.channelSettingsOpen.set(false);
        this.channelSettingsError.set('');

        //Reset community settings
        this.communitySettingsOpen.set(false);
        this.communitySettingsError.set('');

        this.inviteError.set('');

        //Reset the channel creation form
        this.channelFormOpen.set(false);
        this.channelCreationError.set('');

        //Reset unread counts when changing community
        ++this.unreadRequest;
        this.unreadCounts.set({});

        this.clearTypingUsers();
        this.realtimeService.watchChannel(null);
        this.pendingEvents = [];
        const request = ++this.communityRequest;
        ++this.historyRequest;

        this.selectedCommunity.set(community);
        this.selectedChannel.set(null);
        this.channels.set([]);
        this.messages.set([]);
        this.members.set([]);
        this.canJoin.set(false);
        this.errorMessage.set('');
        this.loading.set(false);

        try {
            const channels = await firstValueFrom(
                this.communityService.getChannels(community.id)
            );

            const members = await firstValueFrom(
                this.communityService.getMembers(community.id)
            );

            if (request !== this.communityRequest) return;

            //Retrieve private community details
            if (!community.is_public) {
                const details = await firstValueFrom(
                    this.communityService.getCommunity(community.id)
                );

                if (request !== this.communityRequest) return;

                this.selectedCommunity.set(details);
            }
            this.channels.set(channels);
            void this.refreshUnreadCounts();
            this.members.set(members);
            void this.refreshPresences();

            if (channels.length > 0) {
                await this.selectChannel(channels[0]);
            }
        } catch (error) {
            if (request !== this.communityRequest) return;

            if (error instanceof HttpErrorResponse && error.status === 403) {
                this.canJoin.set(community.is_public);
            } else {
                this.errorMessage.set('Unable to load community.');
            }
        }
    }

    //Join the selected public community
    async joinCommunity(): Promise<void> {
        const community = this.selectedCommunity();
        if (!community) return;

        try {
            await firstValueFrom(this.communityService.joinCommunity(community.id));

            if (this.selectedCommunity()?.id === community.id) {
                await this.selectCommunity(community);
            }
        } catch {
            this.errorMessage.set('Unable to join community.');
        }
    }

    //Select a channel and retrieve its messages
    async selectChannel(channel: Channel): Promise<void> {
        //Reset channel settings
        this.channelSettingsOpen.set(false);
        this.channelSettingsError.set('');

        this.clearTypingUsers();
        const request = ++this.historyRequest;

        this.selectedChannel.set(channel);
        this.messages.set([]);
        this.messageContent = '';
        this.errorMessage.set('');
        this.loading.set(true);
        this.pendingEvents = [];
        this.realtimeService.watchChannel(channel.id);
        try {
            const messages = await firstValueFrom(this.chatService.getMessages(channel.id));
            //Display messages in chronological order
            if (request === this.historyRequest) {
                this.messages.set([...messages].reverse());

                for (const event of this.pendingEvents) {
                    this.applyRealtimeEvent(event);
                }

                this.pendingEvents = [];
            }
        } catch {
            if (request === this.historyRequest) {
                this.errorMessage.set('Unable to load messages.');
            }
        } finally {
            if (request === this.historyRequest) {
                this.loading.set(false);
                void this.markChannelAsRead();
            }
        }
    }

    //Send a new message
    async sendMessage(): Promise<void> {
        const channel = this.selectedChannel();
        const content = this.messageContent.trim();

        if (!channel || !content || !this.canPost() || this.sending()) return;

        this.sending.set(true);
        this.errorMessage.set('');
        try {
            const message = await firstValueFrom(
                this.chatService.createMessage(channel.id, {content})
            );
            if (this.selectedChannel()?.id === channel.id) {
                this.messages.update(messages =>
                    messages.some(existing => existing.id === message.id)
                        ? messages
                        : [...messages, message]
                );
                this.messageContent = '';
                void this.markChannelAsRead();
            }
        } catch {
            this.errorMessage.set('Unable to send message.');
        } finally {
            this.sending.set(false);
        }
    }

    //Check message deletion permissions
    canDelete(message: Message): boolean {
        return message.author_id === this.authService.currentUser()?.id ||
            this.canModerate();
    }

    //Delete a message
    async deleteMessage(message: Message): Promise<void> {
        if (!this.canDelete(message)) return;

        try {
            await firstValueFrom(
                this.chatService.deleteMessage(message.channel_id, message.id)
            );

            this.messages.update(messages =>
                messages.filter(existing => existing.id !== message.id)
            );
        } catch {
            this.errorMessage.set('Unable to delete message.');
        }
    }

    //Display the author's identity
    getAuthorName(authorId: string): string {
        const user = this.authService.currentUser();
        if (user?.id === authorId) {
            return user.username;
        }
        return this.userProfiles()[authorId]?.username ?? `User ${authorId.slice(0, 8)}`;
    }

    //Reload the selected channel
    refreshMessages(): void {
        const channel = this.selectedChannel();

        if (channel) {
            void this.selectChannel(channel);
        }
    }

    logout(): void {
        this.authService.logout();
    }

    //Handle incoming realtime events
    private handleRealtimeEvent(event: RealtimeEvent): void {
        //Update user presence
        if (event.type === 'PresenceUpdate') {
            this.presences.update(presences => ({...presences, [event.payload.user_id]: event.payload.status}));
            return;
        }

        if (event.type === 'TypingStart') {
            if (event.payload.channel_id === this.selectedChannel()?.id && event.payload.user_id !== this.authService.currentUser()?.id) {
                this.showTypingUser(event.payload.user_id);
            }
            return;
        }
        if (event.type !== 'MessageCreate' && event.type !== 'MessageDelete') {
            return;
        }

        if (event.payload.channel_id !== this.selectedChannel()?.id) {
            return;
        }

        if (this.loading()) {
            this.pendingEvents.push(event);
            return;
        }

        this.applyRealtimeEvent(event);
        if (event.type === 'MessageCreate') {
            void this.markChannelAsRead();
        }
    }

    //Update the local message history
    private applyRealtimeEvent(event: RealtimeEvent): void {
        switch (event.type) {
            case 'MessageCreate': {
                const message: Message = {
                    ...event.payload,
                    deleted_at: null,
                };
                this.messages.update(messages =>
                    messages.some(existing => existing.id === message.id)
                        ? messages
                        : [...messages, message]
                );
                break;
            }
            case 'MessageDelete':
                this.messages.update(messages =>
                    messages.filter(message =>
                        message.id !== event.payload.message_id
                    )
                );
                break;
        }
    }

    //Notify other users when typing
    onTyping(): void {
        const channel = this.selectedChannel();
        if (!channel || !this.canPost() || !this.realtimeService.connected()) return;
        const now = Date.now();
        //Limit typing events to one every two seconds
        if (now - this.lastTypingSent < 2000) return;
        this.lastTypingSent = now;
        this.realtimeService.sendTyping(channel.id);
    }

    //Display a typing indicator for five seconds
    private showTypingUser(userId: string): void {
        const previousTimer = this.typingTimers.get(userId);
        if (previousTimer !== undefined) {
            window.clearTimeout(previousTimer);
        }
        this.typingUsers.update(users =>
            users.includes(userId) ? users : [...users, userId]
        );
        const timer = window.setTimeout(() => {
            this.typingUsers.update(users =>
                users.filter(id => id !== userId)
            );
            this.typingTimers.delete(userId);
        }, 5000);
        this.typingTimers.set(userId, timer);
    }

    //Retrieve unread message counts for all available channels
    private async refreshUnreadCounts(): Promise<void> {
        const request = ++this.unreadRequest;
        const counts = await Promise.all(
            this.channels().map(async channel => {
                try {
                    const response = await firstValueFrom(
                        this.chatService.getUnreadCount(channel.id)
                    );
                    return {channelId: channel.id, count: response.unread_count};
                } catch {
                    return null;
                }
            })
        );
        //Ignore outdated responses
        if (request !== this.unreadRequest) return;
        const unreadCounts: Record<string, number> = {};
        for (const result of counts) {
            if (result !== null) {
                unreadCounts[result.channelId] = result.count;
            }
        }
        this.unreadCounts.set(unreadCounts);
    }

    //Update the read state of the selected channel
    private async markChannelAsRead(): Promise<void> {
        const channel = this.selectedChannel();
        const messages = this.messages();
        if (!channel || messages.length === 0 || this.loading()) return;
        if (document.visibilityState !== 'visible') return;
        const lastMessage = messages[messages.length - 1];
        try {
            await firstValueFrom(this.chatService.updateReadState(channel.id, {message_id: lastMessage.id,}));
            await this.refreshUnreadCounts();
        } catch (error) {
            console.warn('Unable to update read state.', error)
        }
    }

    //Create a new community
    async createCommunity(payload: CreateCommunityRequest): Promise<void> {
        if (this.creatingCommunity()) return;
        this.creatingCommunity.set(true);
        this.communityCreationError.set('');
        try {
            const community = await firstValueFrom(
                this.communityService.createCommunity(payload)
            );
            //Add the new community to the sidebar
            this.communities.update(communities => [community, ...communities,]);
            //Close the creation form
            this.communityFormOpen.set(false);
            //Open the newly created community
            await this.selectCommunity(community);
        } catch {
            this.communityCreationError.set('Unable to create community.');
        } finally {
            this.creatingCommunity.set(false);
        }
    }

    //Create a new channel
    async createChannel(payload: CreateChannelRequest): Promise<void> {
        const community = this.selectedCommunity();

        if (!community || !this.canModerate() || this.creatingChannel()) return;

        this.creatingChannel.set(true);
        this.channelCreationError.set('');

        try {
            //Place the new channel after existing channels
            const position = Math.max(
                -1,
                ...this.channels().map(channel => channel.position)
            ) + 1;

            const channel = await firstValueFrom(
                this.communityService.createChannel(community.id, {
                    ...payload,
                    position,
                })
            );

            if (this.selectedCommunity()?.id !== community.id) return;

            //Add the channel to the sidebar
            this.channels.update(channels => [...channels, channel]);

            //Close the creation form
            this.channelFormOpen.set(false);

            //Open the newly created channel
            await this.selectChannel(channel);

            void this.refreshUnreadCounts();
        } catch {
            if (this.selectedCommunity()?.id === community.id) {
                this.channelCreationError.set('Unable to create channel.');
            }
        } finally {
            this.creatingChannel.set(false);
        }
    }

    //Join a community using an invitation code
    async joinByInvite(code: string): Promise<void> {
        if (this.joiningCommunity()) return;

        this.joiningCommunity.set(true);
        this.communityJoinError.set('');

        try {
            const member = await firstValueFrom(
                this.communityService.joinByInvite(code)
            );

            const community = await firstValueFrom(
                this.communityService.getCommunity(member.community_id)
            );

            //Add the community to the sidebar if necessary
            this.communities.update(communities =>
                communities.some(existing => existing.id === community.id)
                    ? communities
                    : [...communities, community]
            );

            this.joinFormOpen.set(false);

            //Open the joined community
            await this.selectCommunity(community);
        } catch (error) {
            if (error instanceof HttpErrorResponse) {
                switch (error.status) {
                    case 404:
                        this.communityJoinError.set('Invalid invitation code.');
                        break;
                    case 409:
                        this.communityJoinError.set('You are already a member of this community.');
                        break;
                    default:
                        this.communityJoinError.set('Unable to join community.');
                }
            } else {
                this.communityJoinError.set('Unable to join community.');
            }
        } finally {
            this.joiningCommunity.set(false);
        }
    }

    //Generate a new community invitation code
    async regenerateInvite(): Promise<void> {
        const community = this.selectedCommunity();

        if (!community || !this.canModerate() || this.generatingInvite()) return;

        this.generatingInvite.set(true);
        this.inviteError.set('');

        try {
            const response = await firstValueFrom(this.communityService.regenerateInvite(community.id));
            //Update the community list
            this.communities.update(communities =>
                communities.map(existing =>
                    existing.id === response.community_id ? {...existing, invite_code: response.invite_code} : existing)
            );
            //Update the selected community
            const selected = this.selectedCommunity();
            if (selected?.id === response.community_id) {
                this.selectedCommunity.set({...selected, invite_code: response.invite_code});
            }
        } catch {
            if (this.selectedCommunity()?.id === community.id) {
                this.inviteError.set('Unable to generate invitation code.');
            }
        } finally {
            this.generatingInvite.set(false);
        }
    }

    //Update the selected community
    async updateCommunity(payload: UpdateCommunityRequest): Promise<void> {
        const community = this.selectedCommunity();

        if (!community || !this.isOwner() || this.savingCommunity()) return;

        this.savingCommunity.set(true);
        this.communitySettingsError.set('');

        try {
            const updated = await firstValueFrom(
                this.communityService.updateCommunity(community.id, payload)
            );

            this.communities.update(communities =>
                communities.map(existing =>
                    existing.id === updated.id ? updated : existing
                )
            );

            if (this.selectedCommunity()?.id === updated.id) {
                this.selectedCommunity.set(updated);
                this.communitySettingsOpen.set(false);
            }
        } catch {
            if (this.selectedCommunity()?.id === community.id) {
                this.communitySettingsError.set('Unable to update community.');
            }
        } finally {
            this.savingCommunity.set(false);
        }
    }

    //Delete the selected community
    async deleteCommunity(): Promise<void> {
        const community = this.selectedCommunity();

        if (!community || !this.isOwner() || this.savingCommunity()) return;

        //Ask for confirmation before deleting
        if (!window.confirm(`Are you sure you want to delete ${community.name}?`)) return;

        this.savingCommunity.set(true);
        this.communitySettingsError.set('');

        try {
            await firstValueFrom(
                this.communityService.deleteCommunity(community.id)
            );

            this.communities.update(communities =>
                communities.filter(existing => existing.id !== community.id)
            );

            if (this.selectedCommunity()?.id !== community.id) return;

            this.communitySettingsOpen.set(false);

            const nextCommunity = this.communities()[0];

            if (nextCommunity) {
                await this.selectCommunity(nextCommunity);
            } else {
                ++this.communityRequest;
                ++this.historyRequest;
                ++this.unreadRequest;

                this.realtimeService.watchChannel(null);
                this.clearTypingUsers();
                this.pendingEvents = [];

                this.selectedCommunity.set(null);
                this.selectedChannel.set(null);
                this.channels.set([]);
                this.messages.set([]);
                this.members.set([]);
                this.unreadCounts.set({});
                this.canJoin.set(false);
                this.loading.set(false);
                this.messageContent = '';
            }
        } catch {
            if (this.selectedCommunity()?.id === community.id) {
                this.communitySettingsError.set('Unable to delete community.');
            }
        } finally {
            this.savingCommunity.set(false);
        }
    }

    //Update the selected channel
    async updateChannel(payload: UpdateChannelRequest): Promise<void> {
        const channel = this.selectedChannel();

        if (!channel || !this.canModerate() || this.savingChannel()) return;

        this.savingChannel.set(true);
        this.channelSettingsError.set('');

        try {
            const updated = await firstValueFrom(
                this.communityService.updateChannel(channel.id, payload)
            );

            //Update the channel list
            this.channels.update(channels =>
                channels.map(existing =>
                    existing.id === updated.id ? updated : existing
                )
            );

            //Update the selected channel
            if (this.selectedChannel()?.id === updated.id) {
                this.selectedChannel.set(updated);
                this.channelSettingsOpen.set(false);
            }
        } catch {
            if (this.selectedChannel()?.id === channel.id) {
                this.channelSettingsError.set('Unable to update channel.');
            }
        } finally {
            this.savingChannel.set(false);
        }
    }

    //Delete the selected channel
    async deleteChannel(): Promise<void> {
        const channel = this.selectedChannel();
        const community = this.selectedCommunity();

        if (!channel || !community || !this.canModerate() || this.savingChannel()) return;

        //Ask for confirmation before deleting
        if (!window.confirm(`Are you sure you want to delete #${channel.name}?`)) return;

        this.savingChannel.set(true);
        this.channelSettingsError.set('');

        try {
            await firstValueFrom(
                this.communityService.deleteChannel(channel.id)
            );

            //Reload the community after deletion
            if (this.selectedCommunity()?.id === community.id) {
                await this.selectCommunity(community);
            }
        } catch {
            if (this.selectedChannel()?.id === channel.id) {
                this.channelSettingsError.set('Unable to delete channel.');
            }
        } finally {
            this.savingChannel.set(false);
        }
    }

    //Update a community member's role
    async updateMemberRole(request: { userId: string; role: CommunityRole; }): Promise<void> {
        const community = this.selectedCommunity();

        if (!community || !this.isOwner() || this.savingMember()) return;

        this.savingMember.set(true);
        this.memberError.set('');

        try {
            const updated = await firstValueFrom(
                this.communityService.updateMemberRole(
                    community.id,
                    request.userId,
                    request.role
                )
            );

            if (this.selectedCommunity()?.id !== community.id) return;

            //Update the member list
            this.members.update(members =>
                members.map(member =>
                    member.user_id === updated.user_id ? updated : member
                )
            );
        } catch {
            if (this.selectedCommunity()?.id === community.id) {
                this.memberError.set('Unable to update member role.');
            }
        } finally {
            this.savingMember.set(false);
        }
    }

    //Remove a member from the selected community
    async kickMember(member: Member): Promise<void> {
        const community = this.selectedCommunity();

        if (!community || !this.canModerate() || this.savingMember()) return;

        if (member.role === 'owner') return;
        if (member.user_id === this.authService.currentUser()?.id) return;
        if (!this.isOwner() && member.role !== 'member') return;

        //Ask for confirmation
        if (!window.confirm(`Remove ${this.getAuthorName(member.user_id)} from the community?`)) return;

        this.savingMember.set(true);
        this.memberError.set('');

        try {
            await firstValueFrom(
                this.communityService.kickMember(community.id, member.user_id)
            );
            if (this.selectedCommunity()?.id !== community.id) return;
            //Remove the member from the local list
            this.members.update(members =>
                members.filter(existing => existing.user_id !== member.user_id)
            );
        } catch {
            if (this.selectedCommunity()?.id === community.id) {
                this.memberError.set('Unable to remove member.');
            }
        } finally {
            this.savingMember.set(false);
        }
    }

    //Leave the selected community
    async leaveCommunity(): Promise<void> {
        const community = this.selectedCommunity();

        if (!community || !this.currentRole() || this.isOwner() || this.savingCommunity()) return;

        //Ask for confirmation
        if (!window.confirm(`Are you sure you want to leave ${community.name}?`)) return;

        this.savingCommunity.set(true);
        this.communitySettingsError.set('');

        try {
            await firstValueFrom(this.communityService.leaveCommunity(community.id));
            if (this.selectedCommunity()?.id !== community.id) return;
            this.communitySettingsOpen.set(false)
            //Reload the community directory
            await this.loadCommunities();
        } catch {
            if (this.selectedCommunity()?.id === community.id) {
                this.communitySettingsError.set('Unable to leave community.');
            }
        } finally {
            this.savingCommunity.set(false);
        }
    }

    //Load uncached user profiles
    private loadUserProfiles(userIds: Set<string>): void {
        for (const userId of userIds) {
            if (userId === this.authService.currentUser()?.id || this.userProfiles()[userId] || this.pendingProfiles.has(userId)) continue;
            this.pendingProfiles.add(userId);
            this.authService.getUserProfile(userId)
                .pipe(takeUntilDestroyed(this.destroyRef), finalize(() => this.pendingProfiles.delete(userId)))
                .subscribe({
                    next: profile => {
                        this.userProfiles.update(profiles => ({
                            ...profiles,
                            [userId]: profile,
                        }));
                    },
                    error: () => {
                        console.warn(`Unable to retrieve profile ${userId}`);
                    },
                });
        }
    }

    //Refresh community member presences
    private async refreshPresences(): Promise<void> {
        const community = this.selectedCommunity();
        if (!community || !this.currentRole()) return;
        const request = ++this.presenceRequest;
        const communityRequest = this.communityRequest;
        try {
            const presences = await firstValueFrom(
                this.communityService.getPresences(community.id)
            );
            if (request !== this.presenceRequest ||
                communityRequest !== this.communityRequest) return;
            const statuses: Record<string, PresenceStatus> = {};
            for (const presence of presences) {
                statuses[presence.user_id] = presence.status;
            }
            this.presences.set(statuses);
        } catch {
            if (request === this.presenceRequest &&
                communityRequest === this.communityRequest) {
                this.presences.set({});
            }
        }
    }
}