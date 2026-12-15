import {Component, input, output} from '@angular/core';
import {Message} from '../../../../core/models/chat.model';
import {MessageItemComponent} from '../message-item/message-item.component';

@Component({
    selector: 'app-message-list',
    standalone: true,
    imports: [MessageItemComponent],
    templateUrl: './message-list.component.html',
    styleUrl: './message-list.component.css',
})
export class MessageListComponent {
    //Data received from the parent component
    readonly messages = input.required<Message[]>();
    readonly channelName = input.required<string>();
    readonly loading = input<boolean>(false);
    readonly currentUserId = input<string | null>(null);
    readonly currentUsername = input<string>('');
    readonly canModerate = input<boolean>(false);
    readonly currentAvatarKey = input<string | null>(null);
    //Event emitted when a message deletion is requested
    readonly deleteRequested = output<Message>();

    //Check message deletion permissions
    canDelete(message: Message): boolean {
        return message.author_id === this.currentUserId() || this.canModerate();
    }

    //Display the author's identity
    getAuthorName(authorId: string): string {
        if (authorId === this.currentUserId()) {
            return this.currentUsername();
        }

        return `User ${authorId.slice(0, 8)}`;
    }
}