import {Component, input, output} from '@angular/core';
import {DatePipe} from '@angular/common';
import {Message} from '../../../../core/models/chat.model';
import {UserAvatarComponent} from '../user-avatar/user-avatar.component';

@Component({
    selector: 'app-message-item',
    standalone: true,
    imports: [DatePipe, UserAvatarComponent],
    templateUrl: './message-item.component.html',
    styleUrl: './message-item.component.css',
})
export class MessageItemComponent {
    //Data received from the parent component
    readonly message = input.required<Message>();
    readonly authorName = input.required<string>();
    readonly canDelete = input<boolean>(false);
    readonly avatarKey = input<string | null>(null);

    //Event emitted when a message deletion is requested
    readonly deleteRequested = output<Message>();
}