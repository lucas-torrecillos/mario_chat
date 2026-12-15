import {Component, input, output} from '@angular/core';
import {RouterLink} from '@angular/router';
import {UserAvatarComponent} from '../user-avatar/user-avatar.component';

@Component({
    selector: 'app-user-panel',
    standalone: true,
    imports: [RouterLink, UserAvatarComponent],
    templateUrl: './user-panel.component.html',
    styleUrl: './user-panel.component.css',
})
export class UserPanelComponent {
    //Data received from the parent component
    readonly username = input<string>('');
    readonly avatarKey = input<string | null>(null);
    readonly connected = input(false);

    //Event emitted when the user logs out
    readonly logoutRequested = output<void>();
}