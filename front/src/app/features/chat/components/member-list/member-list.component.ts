import {Component, input, output, signal} from '@angular/core';
import {CommunityRole, Member,} from '../../../../core/models/community.model';
import {PresenceStatus} from "../../../../core/services/realtime.service";
import { UserAvatarComponent } from '../user-avatar/user-avatar.component';
import {UserProfile} from '../../../../core/models/auth.model';

@Component({
    selector: 'app-member-list',
    standalone: true,
    imports: [UserAvatarComponent],
    templateUrl: './member-list.component.html',
    styleUrl: './member-list.component.css',
})
export class MemberListComponent {
    //Data received from the parent component
    readonly members = input.required<Member[]>();
    readonly currentUserId = input<string | null>(null);
    readonly currentUsername = input('');
    readonly currentRole = input<CommunityRole | undefined>(undefined);
    readonly saving = input(false);
    readonly error = input('');

    readonly expanded = signal(true);

    //Events emitted to the parent component
    readonly roleChangeRequested = output<{
        userId: string;
        role: CommunityRole;
    }>();

    readonly kickRequested = output<Member>();

    //Member presence information
    readonly presences = input<Record<string, PresenceStatus>>({});
    readonly connected = input(false);
    readonly currentAvatarKey = input<string | null>(null);

    readonly userProfiles = input<Record<string, UserProfile>>({});

    //Display the member's identity
    getMemberName(member: Member): string {
        if (member.user_id === this.currentUserId()) {
            return this.currentUsername();
        }

        return this.userProfiles()[member.user_id]?.username ?? `User ${member.user_id.slice(0, 8)}`;
    }

    //Retrieve the member's avatar
    getMemberAvatar(member: Member): string | null {
        if (member.user_id === this.currentUserId()) {
            return this.currentAvatarKey();
        }

        return this.userProfiles()[member.user_id]?.avatar_key ?? null;
    }

    //Check if the current user can change a member's role
    canChangeRole(member: Member): boolean {
        return this.currentRole() === 'owner' &&
            member.role !== 'owner' &&
            member.user_id !== this.currentUserId();
    }

    //Check if the current user can remove a member
    canKick(member: Member): boolean {
        if (
            member.user_id === this.currentUserId() ||
            member.role === 'owner'
        ) return false;

        return this.currentRole() === 'owner' ||
            (this.currentRole() === 'moderator' && member.role === 'member');
    }

    //Promote or demote a member
    changeRole(member: Member): void {
        if (!this.canChangeRole(member) || this.saving()) return;

        this.roleChangeRequested.emit({
            userId: member.user_id,
            role: member.role === 'moderator' ? 'member' : 'moderator',
        });
    }

    //Retrieve the current presence of a member
    getPresence(member: Member): PresenceStatus | 'UNKNOWN' {
        if (!this.connected()) return 'UNKNOWN';
        return this.presences()[member.user_id] ?? 'UNKNOWN';
    }
}