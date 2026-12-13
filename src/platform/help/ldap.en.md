+++
id = "identity.ldap"
module = "identity"
lang = "en"
title = "Sign in with a directory"
screens = ["identity.ldap", "auth.sign-in"]
asks = ["sign in with active directory", "connect ldap", "map a directory group to a role"]
+++
The owner connects the workspace's LDAP or Active Directory. People then sign in with the password the directory keeps. The first time, an account is opened here. A group maps to a role. Only the person's name in the directory is stored.

## How to
1. Open **Directory sign-in** under **System**.
2. Enter the directory's address (`ldaps://directory.acme.example`). Do not put a password in the address.
3. Choose **Search, then sign in** and enter the search base, a filter that contains `{email}`, the service account and its password. Or choose **By the person's name** and enter a name that contains `{email}`, such as `uid={email},ou=people,dc=acme,dc=example`.
4. Map each group to a role and press **Map a group**. A person in none of them is staff. The last owner is not taken off owner.

## Good to know
- A password the directory refuses still tries the password kept here, so a directory that is down is a clear error and a person who is not in it can still sign in.
- The service password is sealed and never shown again. Leave it empty to keep it. A takeout does not carry it.
- Nothing is stored but the person's name in the directory: not the password, and not the groups.
- Somebody who uses a code from an app is still asked for it.
- Erasing an account removes their directory name with it.
