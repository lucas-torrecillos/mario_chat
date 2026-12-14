import { Component, input, output, model } from '@angular/core';
import { FormsModule } from '@angular/forms';

@Component({
  selector: 'app-message-input',
  standalone: true,
  imports: [FormsModule],
  templateUrl: './message-input.component.html',
  styleUrl: './message-input.component.css',
})
export class MessageInputComponent {
  //Data received from the parent component
  readonly channelName = input.required<string>();
  readonly canPost = input<boolean>(false);
  readonly sending = input<boolean>(false);
  readonly loading = input<boolean>(false);
  readonly typingText = input<string>('');

  //Two-way binding for the message content
  readonly content = model<string>('');

  //Events emitted to the parent component
  readonly sendRequested = output<void>();
  readonly typing = output<void>();
}