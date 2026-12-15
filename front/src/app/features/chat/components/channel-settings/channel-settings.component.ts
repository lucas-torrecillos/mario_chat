import { Component, input, output, model } from '@angular/core';
import {
  Channel,
  ChannelType,
  ChannelVisibility,
  UpdateChannelRequest,
} from '../../../../core/models/community.model';

@Component({
  selector: 'app-channel-settings',
  standalone: true,
  templateUrl: './channel-settings.component.html',
  styleUrl: './channel-settings.component.css',
})
export class ChannelSettingsComponent {
  //Data received from the parent component
  readonly channel = input.required<Channel>();
  readonly saving = input(false);
  readonly error = input('');

  readonly expanded = model(false);

  //Events emitted to the parent component
  readonly updateRequested = output<UpdateChannelRequest>();
  readonly deleteRequested = output<void>();

  //Validate the channel name
  isValidName(name: string): boolean {
    return /^[a-z0-9](?:[a-z0-9-]{0,62}[a-z0-9])?$/.test(name.trim().toLowerCase());
  }

  //Submit channel settings
  submitSettings(name: string, type: string, visibility: string): void {
    if (this.saving() || !this.isValidName(name)) return;

    this.updateRequested.emit({
      name: name.trim().toLowerCase(),
      channel_type: type as ChannelType,
      visibility: visibility as ChannelVisibility,
    });
  }
}