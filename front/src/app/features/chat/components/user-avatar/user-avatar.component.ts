import {Component, input} from '@angular/core';
import {getAvatarByKey} from '../../../../core/models/avatars';

@Component({
    selector: 'app-user-avatar',
    standalone: true,
    templateUrl: './user-avatar.component.html',
    styleUrl: './user-avatar.component.css',
})
export class UserAvatarComponent {
    //Data received from the parent component
    readonly avatarKey = input<string | null>(null);
    readonly username = input<string>('');
    //Retrieve the predefined avatar
    protected readonly getAvatar = getAvatarByKey;
}