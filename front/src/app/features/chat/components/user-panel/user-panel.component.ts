import { Component, input, output } from '@angular/core';
import { RouterLink } from '@angular/router';

@Component({
  selector: 'app-user-panel',
  standalone: true,
  imports: [RouterLink],
  templateUrl: './user-panel.component.html',
  styleUrl: './user-panel.component.css',
})
export class UserPanelComponent {
  //Data received from the parent component
  readonly username = input<string>('');

  //Event emitted when the user logs out
  readonly logoutRequested = output<void>();
}