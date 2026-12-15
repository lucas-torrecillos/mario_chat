import {Component, input, model, output} from '@angular/core';
import {Community,} from '../../../../core/models/community.model';
import {UpdateCommunityRequest} from "../../../../core/models/chat.model";

@Component({
    selector: 'app-community-settings',
    standalone: true,
    templateUrl: './community-settings.component.html',
    styleUrl: './community-settings.component.css',
})
export class CommunitySettingsComponent {
    //Data received from the parent component
    readonly community = input.required<Community>();
    readonly saving = input(false);
    readonly error = input('');

    readonly expanded = model(false);

    //Events emitted to the parent component
    readonly updateRequested = output<UpdateCommunityRequest>();
    readonly deleteRequested = output<void>();

    readonly isOwner = input(false);
    readonly leaveRequested = output<void>();

    //Submit community settings
    submitSettings(name: string, description: string): void {
        const trimmedName = name.trim();

        if (this.saving()) return;
        if (trimmedName.length < 2 || trimmedName.length > 100) return;

        this.updateRequested.emit({
            name: trimmedName,
            description: description.trim(),
        });
    }
}