import {Component, input, model, output} from '@angular/core';
import {Community, CreateCommunityRequest} from '../../../../core/models/community.model';

@Component({
    selector: 'app-community-sidebar',
    standalone: true,
    templateUrl: './community-sidebar.component.html',
    styleUrl: './community-sidebar.component.css',
})
export class CommunitySidebarComponent {
    //Data received from the parent component
    readonly communities = input.required<Community[]>();
    readonly selectedCommunityId = input<string | null>(null);

    //Event emitted when a community is selected
    readonly communitySelected = output<Community>();

    //Community creation
    readonly createOpen = model(false);
    readonly creating = input(false);
    readonly creationError = input('');

    readonly createRequested = output<CreateCommunityRequest>();

    //Community invitations
    readonly joinOpen = model(false);
    readonly joining = input(false);
    readonly joinError = input('');
    readonly joinRequested = output<string>();

    //Submit the community creation form
    submitCreation(name: string, description: string, isPublic: boolean): void {
        const trimmedName = name.trim();
        if (trimmedName.length < 2 || trimmedName.length > 100 || this.creating()) return;
        this.createRequested.emit({
            name: trimmedName,
            description: description.trim(),
            is_public: isPublic,
        });
    }

    //Submit an invitation code
    submitInvitation(code: string): void {
        const inviteCode = code.trim().toUpperCase();
        if (!inviteCode || this.joining()) return;
        this.joinRequested.emit(inviteCode);
    }
}