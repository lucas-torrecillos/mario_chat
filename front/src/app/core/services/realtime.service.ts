import { Injectable, inject, signal } from '@angular/core';
import { Subject } from 'rxjs';
import { AuthService } from './auth.service';
import { Message } from '../models/chat.model';
import { environment } from '../../../environments/environment';

export type PresenceStatus = 'ONLINE' | 'IDLE' | 'DND' | 'OFFLINE';

export type RealtimeEvent =
    | { type: 'MessageCreate'; payload: Omit<Message, 'deleted_at'> }
    | { type: 'MessageDelete'; payload: { message_id: string; channel_id: string } }
    | { type: 'TypingStart'; payload: { channel_id: string; user_id: string; started_at: string } }
    | { type: 'PresenceUpdate'; payload: { user_id: string; status: PresenceStatus; updated_at: string } };

@Injectable({
    providedIn: 'root',
})
export class RealtimeService {
    private readonly authService = inject(AuthService);

    private socket: WebSocket | null = null;
    private heartbeatTimer: number | null = null;
    private channelId: string | null = null;

    readonly connected = signal(false);
    readonly error = signal('');

    private readonly eventSubject = new Subject<RealtimeEvent>();
    readonly events$ = this.eventSubject.asObservable();

    //Establish the WebSocket connection
    connect(): void {
        if (this.socket) return;

        const token = this.authService.getAccessToken();
        if (!token) return;

        this.error.set('');

        const socket = new WebSocket(`${environment.wsBaseUrl}/ws`);
        this.socket = socket;

        socket.onmessage = event => {
            if (this.socket !== socket) return;

            try {
                this.handleMessage(JSON.parse(event.data));
            } catch {
                this.error.set('Invalid WebSocket message.');
            }
        };

        socket.onerror = () => {
            if (this.socket === socket) {
                this.error.set('WebSocket connection failed.');
            }
        };

        socket.onclose = () => {
            if (this.socket !== socket) return;

            this.stopHeartbeat();
            this.connected.set(false);
            this.socket = null;
        };
    }

    //Handle messages received from the server
    private handleMessage(message: {
        op: string;
        d?: any;
    }): void {
        switch (message.op) {
            case 'HELLO':
                this.startHeartbeat(message.d.heartbeat_interval_ms);

                this.send('IDENTIFY', {
                    token: this.authService.getAccessToken(),
                });
                break;

            case 'READY':
                this.connected.set(true);
                this.error.set('');

                if (this.channelId) {
                    this.send('SUBSCRIBE', { channel_id: this.channelId });
                }
                break;

            case 'DISPATCH':
                this.eventSubject.next(message.d.event);
                break;

            case 'ERROR':
                this.error.set(message.d.message);
                break;

            case 'HEARTBEAT_ACK':
                break;
        }
    }

    //Send a WebSocket operation
    private send(op: string, data?: object): void {
        if (this.socket?.readyState === WebSocket.OPEN) {
            this.socket.send(JSON.stringify({ op, d: data }));
        }
    }

    //Change the active channel subscription
    watchChannel(channelId: string | null): void {
        if (this.channelId === channelId) return;

        if (this.connected() && this.channelId) {
            this.send('UNSUBSCRIBE', { channel_id: this.channelId });
        }

        this.channelId = channelId;

        if (this.connected() && channelId) {
            this.send('SUBSCRIBE', { channel_id: channelId });
        }
    }

    //Keep the connection alive
    private startHeartbeat(interval: number): void {
        this.stopHeartbeat();

        this.heartbeatTimer = window.setInterval(() => {
            this.send('HEARTBEAT');
        }, interval);
    }

    private stopHeartbeat(): void {
        if (this.heartbeatTimer !== null) {
            window.clearInterval(this.heartbeatTimer);
            this.heartbeatTimer = null;
        }
    }

    //Send a typing indicator
    sendTyping(channelId: string): void {
        if (this.connected()) {
            this.send('TYPING_START', { channel_id: channelId });
        }
    }

    //Update the user's presence
    updatePresence(status: PresenceStatus): void {
        if (this.connected()) {
            this.send('PRESENCE_UPDATE', { status });
        }
    }

    //Close the connection and release resources
    disconnect(): void {
        this.stopHeartbeat();

        this.socket?.close();
        this.socket = null;
        this.channelId = null;
        this.connected.set(false);
        this.error.set('');
    }
}