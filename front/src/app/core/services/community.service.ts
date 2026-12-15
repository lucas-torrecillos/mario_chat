import {inject, Injectable} from '@angular/core';
import {HttpClient, HttpParams} from '@angular/common/http';
import {Observable} from 'rxjs';
import {environment} from '../../../environments/environment';
import {UpdateChannelRequest, UpdateCommunityRequest} from "../models/chat.model";
import {
    Channel,
    Community, CommunityRole,
    CreateChannelRequest,
    CreateCommunityRequest,
    InviteCodeResponse,
    Member,
    PaginatedCommunitiesResponse
} from '../models/community.model';
import { MemberPresence } from '../models/community.model';

@Injectable({
    providedIn: 'root',
})
export class CommunityService {
    private readonly http = inject(HttpClient);
    private readonly baseUrl = environment.apiBaseUrl;

    //Retrieve the public community directory
    getCommunities(limit: number = 50, cursor?: string): Observable<PaginatedCommunitiesResponse> {
        let params = new HttpParams().set('limit', limit);

        if (cursor) {
            params = params.set('cursor', cursor);
        }

        return this.http.get<PaginatedCommunitiesResponse>(`${this.baseUrl}/communities`, {params});
    }

    //Retrieve a specific community
    getCommunity(communityId: string): Observable<Community> {
        return this.http.get<Community>(`${this.baseUrl}/communities/${communityId}`);
    }

    //Create a community
    createCommunity(payload: CreateCommunityRequest): Observable<Community> {
        return this.http.post<Community>(`${this.baseUrl}/communities`, payload);
    }

    //Join a public community
    joinCommunity(communityId: string): Observable<Member> {
        return this.http.post<Member>(`${this.baseUrl}/communities/${communityId}/join`, {});
    }

    //Join a community using an invitation
    joinByInvite(code: string): Observable<Member> {
        return this.http.post<Member>(`${this.baseUrl}/invites/${encodeURIComponent(code)}/join`, {});
    }

    //Leave a community
    leaveCommunity(communityId: string): Observable<void> {
        return this.http.delete<void>(`${this.baseUrl}/communities/${communityId}/leave`);
    }

    //Retrieve the channels of a community
    getChannels(communityId: string): Observable<Channel[]> {
        return this.http.get<Channel[]>(`${this.baseUrl}/communities/${communityId}/channels`);
    }

    //Create a channel
    createChannel(communityId: string, payload: CreateChannelRequest): Observable<Channel> {
        return this.http.post<Channel>(`${this.baseUrl}/communities/${communityId}/channels`, payload);
    }

    //Retrieve the members of a community
    getMembers(communityId: string): Observable<Member[]> {
        return this.http.get<Member[]>(`${this.baseUrl}/communities/${communityId}/members`);
    }

    //Retrieve community member presences
    getPresences(communityId: string): Observable<MemberPresence[]> {
        return this.http.get<MemberPresence[]>(
            `${this.baseUrl}/communities/${communityId}/presences`
        );
    }

    //Generate a new invitation code
    regenerateInvite(communityId: string): Observable<InviteCodeResponse> {
        return this.http.post<InviteCodeResponse>(`${this.baseUrl}/communities/${communityId}/invite/regenerate`, {});
    }

    //Update a community
    updateCommunity(communityId: string, payload: UpdateCommunityRequest): Observable<Community> {
        return this.http.patch<Community>(`${this.baseUrl}/communities/${communityId}`, payload);
    }

    //Delete a community
    deleteCommunity(communityId: string): Observable<void> {
        return this.http.delete<void>(`${this.baseUrl}/communities/${communityId}`);
    }

    //Update a channel
    updateChannel(channelId: string, payload: UpdateChannelRequest): Observable<Channel> {
        return this.http.patch<Channel>(`${this.baseUrl}/channels/${channelId}`, payload);
    }

    //Delete a channel
    deleteChannel(channelId: string): Observable<void> {
        return this.http.delete<void>(`${this.baseUrl}/channels/${channelId}`);
    }

    //Update the role of a community member
    updateMemberRole(
        communityId: string,
        userId: string,
        role: CommunityRole
    ): Observable<Member> {
        return this.http.patch<Member>(
            `${this.baseUrl}/communities/${communityId}/members/${userId}/role`,
            {role}
        );
    }

    //Remove a member from a community
    kickMember(communityId: string, userId: string): Observable<void> {
        return this.http.delete<void>(
            `${this.baseUrl}/communities/${communityId}/members/${userId}`
        );
    }

    //Retrieve communities joined by the current user
    getMyCommunities(): Observable<Community[]> {
        return this.http.get<Community[]>(`${this.baseUrl}/communities/me`);
    }
}
