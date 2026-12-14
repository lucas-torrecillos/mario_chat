import { Component, input, output } from '@angular/core';
import { Channel } from '../../../../core/models/community.model';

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

  //Event emitted when a channel is selected
  readonly channelSelected = output<Channel>();
}