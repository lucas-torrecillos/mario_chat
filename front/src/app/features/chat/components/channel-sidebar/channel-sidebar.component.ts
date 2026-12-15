import {Component, input, output, model} from '@angular/core';
import {Channel, CreateChannelRequest, ChannelType, ChannelVisibility} from '../../../../core/models/community.model';

@Component({
    selector: 'app-channel-sidebar',
    standalone: true,
    templateUrl: './channel-sidebar.component.html',
    styleUrl: './channel-sidebar.component.css',
})
export class ChannelSidebarComponent {
    //Data received from the parent component
    readonly communityName = input<string>('Mario Chat');
    readonly channels = input.required<Channel[]>();
    readonly selectedChannelId = input<string | null>(null);
    readonly unreadCounts = input<Record<string, number>>({});

    //Channel creation
    readonly canManage = input(false);
    readonly createOpen = model(false);
    readonly creating = input(false);
    readonly creationError = input('');

    //Events emitted to the parent component
    readonly channelSelected = output<Channel>();
    readonly createRequested = output<CreateChannelRequest>();

    //Submit the channel creation form
    submitCreation(name: string, type: string, visibility: string): void {
        const trimmedName = name.trim().toLowerCase();
        if (!this.canManage() || this.creating()) return;
        if (!/^[a-z0-9](?:[a-z0-9-]{0,62}[a-z0-9])?$/.test(trimmedName)) return;
        this.createRequested.emit({
            name: trimmedName,
            channel_type: type as ChannelType,
            visibility: visibility as ChannelVisibility,
        });
    }
}