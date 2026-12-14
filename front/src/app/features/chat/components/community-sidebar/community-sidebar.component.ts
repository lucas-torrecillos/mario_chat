import {Component, input, output, model} from '@angular/core';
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

    //Submit the community creation form
    submitCreation(name: string, description: string): void {
        const trimmedName = name.trim();

        if (trimmedName.length < 2 || trimmedName.length > 100 || this.creating()) return;

        this.createRequested.emit({
            name: trimmedName,
            description: description.trim(),
            is_public: true,
        });
    }
}