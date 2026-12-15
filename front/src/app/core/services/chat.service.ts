import {Injectable, inject} from '@angular/core';
import {HttpClient, HttpParams} from '@angular/common/http';
import {Observable} from 'rxjs';
import {environment} from '../../../environments/environment';
import {
    Message,
    CreateMessageRequest,
    ReadState,
    UpdateReadStateRequest,
    UnreadCountResponse,
} from '../models/chat.model';

@Injectable({providedIn: 'root',})
export class ChatService {
    private readonly http = inject(HttpClient);
    private readonly baseUrl = environment.apiBaseUrl;

    //Retrieve the message history
    getMessages(channelId: string, limit: number = 50, before?: string): Observable<Message[]> {
        let params = new HttpParams().set('limit', limit);

        if (before) {
            params = params.set('before', before);
        }

        return this.http.get<Message[]>(`${this.baseUrl}/channels/${channelId}/messages`, {params});
    }

    //Create a message
    createMessage(channelId: string, payload: CreateMessageRequest): Observable<Message> {
        return this.http.post<Message>(`${this.baseUrl}/channels/${channelId}/messages`, payload);
    }

    //Delete a message
    deleteMessage(channelId: string, messageId: string): Observable<void> {
        return this.http.delete<void>(`${this.baseUrl}/channels/${channelId}/messages/${messageId}`);
    }

    //Retrieve the read state
    getReadState(channelId: string): Observable<ReadState | null> {
        return this.http.get<ReadState | null>(`${this.baseUrl}/channels/${channelId}/read-state`);
    }

    //Update the read state
    updateReadState(channelId: string, payload: UpdateReadStateRequest): Observable<ReadState> {
        return this.http.put<ReadState>(`${this.baseUrl}/channels/${channelId}/read-state`, payload);
    }

    //Retrieve the unread message count
    getUnreadCount(channelId: string): Observable<UnreadCountResponse> {
        return this.http.get<UnreadCountResponse>(`${this.baseUrl}/channels/${channelId}/unread-count`);
    }
}