import { Component, input, output, signal } from '@angular/core';

@Component({
  selector: 'app-community-invite',
  standalone: true,
  templateUrl: './community-invite.component.html',
  styleUrl: './community-invite.component.css',
})
export class CommunityInviteComponent {
  //Data received from the parent component
  readonly inviteCode = input<string | null>(null);
  readonly generating = input(false);
  readonly error = input('');

  readonly expanded = signal(false);
  readonly copyMessage = signal('');

  //Event emitted when a new invitation is requested
  readonly regenerateRequested = output<void>();

  //Copy the invitation code to the clipboard
  async copyInvite(): Promise<void> {
    const code = this.inviteCode();

    if (!code) return;

    try {
      await navigator.clipboard.writeText(code);
      this.copyMessage.set('Copied!');
    } catch {
      this.copyMessage.set('Unable to copy.');
    }
  }

  //Generate a new invitation code
  regenerate(): void {
    this.copyMessage.set('');
    this.regenerateRequested.emit();
  }
}