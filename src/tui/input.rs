use super::*;

impl LanShareTui {
    pub fn handle_key(&mut self, key: KeyEvent) {
        if key == KeyEvent::CtrlC {
            self.should_quit = true;
            return;
        }

        // 0. Initial Secret Setup Dialog
        if !self.secret_confirmed {
            match key {
                KeyEvent::Esc => {
                    self.should_quit = true;
                }
                KeyEvent::Tab => {
                    self.ring_secret = generate_random_password();
                    self.secret_cursor_idx = self.ring_secret.chars().count();
                    self.set_flash("Generated new random Share-Ring secret.");
                }
                KeyEvent::F(2) | KeyEvent::CtrlInsert | KeyEvent::CtrlY => {
                    let s = self.ring_secret.trim().to_string();
                    self.copy_to_clipboard(&s, "Share-Ring Secret");
                }
                KeyEvent::MouseClick { col, row } => {
                    if let Some((btn_row, c_start, c_end)) = self.last_login_copy_bounds {
                        if row == btn_row && col >= c_start && col <= c_end {
                            let s = self.ring_secret.trim().to_string();
                            self.copy_to_clipboard(&s, "Share-Ring Secret");
                        }
                    }
                }
                KeyEvent::Enter => {
                    if self.ring_secret.trim().len() >= MIN_SECRET_LEN {
                        self.ring_secret = self.ring_secret.trim().to_string();
                        self.secret_cursor_idx = self.ring_secret.chars().count();
                        self.secret_confirmed = true;
                        self.show_secret_plain = false;
                        self.trigger_lan_scan();
                    } else {
                        self.set_flash(format!(
                            "Secret must be at least {} characters.",
                            MIN_SECRET_LEN
                        ));
                    }
                }
                KeyEvent::Left => {
                    if self.secret_cursor_idx > 0 {
                        self.secret_cursor_idx -= 1;
                    }
                }
                KeyEvent::Right => {
                    if self.secret_cursor_idx < self.ring_secret.chars().count() {
                        self.secret_cursor_idx += 1;
                    }
                }
                KeyEvent::Home => {
                    self.secret_cursor_idx = 0;
                }
                KeyEvent::End => {
                    self.secret_cursor_idx = self.ring_secret.chars().count();
                }
                KeyEvent::Backspace => {
                    let mut chars: Vec<char> = self.ring_secret.chars().collect();
                    if self.secret_cursor_idx > 0 && !chars.is_empty() {
                        self.secret_cursor_idx -= 1;
                        if self.secret_cursor_idx < chars.len() {
                            chars.remove(self.secret_cursor_idx);
                        }
                        self.ring_secret = chars.into_iter().collect();
                    }
                }
                KeyEvent::Delete => {
                    let mut chars: Vec<char> = self.ring_secret.chars().collect();
                    if self.secret_cursor_idx < chars.len() {
                        chars.remove(self.secret_cursor_idx);
                        self.ring_secret = chars.into_iter().collect();
                    }
                }
                KeyEvent::CtrlU => {
                    self.ring_secret.clear();
                    self.secret_cursor_idx = 0;
                }
                KeyEvent::ShiftInsert | KeyEvent::CtrlV => {
                    if let Some(text) = self.get_clipboard_text() {
                        self.replace_secret_str(&text);
                    } else {
                        self.set_flash("Clipboard is empty or unavailable.");
                    }
                }
                KeyEvent::Paste(ref text) => {
                    self.replace_secret_str(text);
                }
                KeyEvent::Char(c) if !c.is_control() => {
                    self.insert_secret_char(c);
                }
                _ => {}
            }
            return;
        }

        // 1. Modal: "How Share-Ring Works" / About
        if self.show_how_it_works {
            match key {
                KeyEvent::Esc
                | KeyEvent::Enter
                | KeyEvent::Char('?')
                | KeyEvent::Char('q')
                | KeyEvent::F(1) => {
                    self.show_how_it_works = false;
                    self.last_about_github_bounds = None;
                    self.last_about_updates_bounds = None;
                }
                KeyEvent::Char('g') | KeyEvent::Char('G') => {
                    self.open_about_url(GITHUB_REPO_URL, "GitHub repository");
                }
                KeyEvent::Char('u') | KeyEvent::Char('U') => {
                    self.open_about_url(GITHUB_RELEASES_URL, "GitHub Releases");
                }
                KeyEvent::MouseClick { col, row } => {
                    let hit = |bounds: Option<(usize, usize, usize)>| {
                        bounds.is_some_and(|(r, c0, c1)| row == r && col >= c0 && col <= c1)
                    };
                    if hit(self.last_about_github_bounds) {
                        self.open_about_url(GITHUB_REPO_URL, "GitHub repository");
                    } else if hit(self.last_about_updates_bounds) {
                        self.open_about_url(GITHUB_RELEASES_URL, "GitHub Releases");
                    }
                }
                _ => {}
            }
            return;
        }

        // 2. Inline Text Input Prompt Modal
        if let Some(mut prompt) = self.active_prompt.take() {
            match key {
                KeyEvent::Esc => {
                    // Cancel prompt
                }
                KeyEvent::Enter => {
                    let val = prompt.value.trim().to_string();
                    match prompt.kind {
                        InputPromptKind::EditSecret => {
                            if val.len() < MIN_SECRET_LEN {
                                prompt.error = Some(format!(
                                    "Share-Ring secret must be at least {} characters.",
                                    MIN_SECRET_LEN
                                ));
                                self.active_prompt = Some(prompt);
                                return;
                            }
                            self.ring_secret = val;
                            self.client_error = None;
                            self.host_error = None;
                            self.set_flash("Updated Share-Ring secret.");
                        }
                        InputPromptKind::DirectIp => {
                            if val.is_empty() {
                                prompt.error = Some("IP address cannot be empty.".to_string());
                                self.active_prompt = Some(prompt);
                                return;
                            }
                            let trimmed = val.trim();
                            let (host, port) = parse_host_and_port(trimmed, DEFAULT_TCP_PORT);
                            if host.parse::<std::net::IpAddr>().is_err()
                                && !trimmed.starts_with("mock://")
                            {
                                prompt.error = Some("Invalid IP address format.".to_string());
                                self.active_prompt = Some(prompt);
                                return;
                            }
                            self.connected_via_direct_ip = true;
                            self.client_ip = host;
                            self.client_port = port;
                            self.selected_peer_name = trimmed.to_string();
                            self.trigger_connect();
                        }
                        InputPromptKind::DestFolder => {
                            if val.is_empty() {
                                prompt.error =
                                    Some("Destination path cannot be empty.".to_string());
                                self.active_prompt = Some(prompt);
                                return;
                            }
                            let path = Self::expand_tilde(&val);
                            match crate::security::ensure_safe_client_dir(&path) {
                                Ok(()) => {
                                    self.client_dest_folder = path;
                                    self.client_error = None;
                                    self.set_flash("Updated download destination folder.");
                                }
                                Err(e) => {
                                    prompt.error = Some(e);
                                    self.active_prompt = Some(prompt);
                                    return;
                                }
                            }
                        }
                        InputPromptKind::AddHostFolder | InputPromptKind::AddHostFile => {
                            let is_file = prompt.kind == InputPromptKind::AddHostFile;
                            if val.is_empty() {
                                prompt.error = Some(if is_file {
                                    "File path cannot be empty.".to_string()
                                } else {
                                    "Folder path cannot be empty.".to_string()
                                });
                                self.active_prompt = Some(prompt);
                                return;
                            }
                            let path = Self::expand_tilde(&val);
                            let res = if is_file {
                                validate_shared_file(&path)
                            } else {
                                validate_shared_folder(&path)
                            };
                            match res {
                                Ok(safe) => {
                                    if !self.host_folders.contains(&safe) {
                                        self.host_share_sizes.invalidate(&safe);
                                        self.host_folders.push(safe.clone());
                                        sort_shared_paths(&mut self.host_folders);
                                        if let Some(pos) =
                                            self.host_folders.iter().position(|p| p == &safe)
                                        {
                                            self.selected_host_folder_idx = pos;
                                        }
                                        if let Some(ref handle) = self.server_handle {
                                            let _ = handle
                                                .update_shared_folders(self.host_folders.clone());
                                        } else if self.ring_secret.trim().len() >= MIN_SECRET_LEN {
                                            self.toggle_server();
                                        }
                                    }
                                    self.host_error = None;
                                    self.set_flash(if is_file {
                                        "Added file to read-only share list."
                                    } else {
                                        "Added folder to read-only share list."
                                    });
                                }
                                Err(e) => {
                                    prompt.error = Some(e);
                                    self.active_prompt = Some(prompt);
                                    return;
                                }
                            }
                        }
                    }
                }
                KeyEvent::Left => {
                    prompt.move_left();
                    self.active_prompt = Some(prompt);
                }
                KeyEvent::Right => {
                    prompt.move_right();
                    self.active_prompt = Some(prompt);
                }
                KeyEvent::Home => {
                    prompt.move_home();
                    self.active_prompt = Some(prompt);
                }
                KeyEvent::End => {
                    prompt.move_end();
                    self.active_prompt = Some(prompt);
                }
                KeyEvent::Backspace => {
                    prompt.delete_backspace();
                    self.active_prompt = Some(prompt);
                }
                KeyEvent::Delete => {
                    prompt.delete_current();
                    self.active_prompt = Some(prompt);
                }
                KeyEvent::CtrlU => {
                    prompt.clear();
                    self.active_prompt = Some(prompt);
                }
                KeyEvent::F(2) | KeyEvent::CtrlInsert | KeyEvent::CtrlY => {
                    let val = prompt.value.trim().to_string();
                    self.active_prompt = Some(prompt);
                    self.copy_to_clipboard(&val, "Input");
                    return;
                }
                KeyEvent::ShiftInsert | KeyEvent::CtrlV => {
                    if let Some(text) = self.get_clipboard_text() {
                        prompt.replace_str(&text);
                    } else {
                        self.set_flash("Clipboard is empty or unavailable.");
                    }
                    self.active_prompt = Some(prompt);
                }
                KeyEvent::Paste(ref text) => {
                    prompt.replace_str(text);
                    self.active_prompt = Some(prompt);
                }
                KeyEvent::Char(c) if !c.is_control() => {
                    prompt.insert_char(c);
                    self.active_prompt = Some(prompt);
                }
                _ => {
                    self.active_prompt = Some(prompt);
                }
            }
            return;
        }

        if key != KeyEvent::Char('q') && key != KeyEvent::Esc {
            self.quit_confirmed = false;
        }
        if key != KeyEvent::Char('S')
            && key != KeyEvent::Enter
            && key != KeyEvent::Delete
            && key != KeyEvent::Char('d')
        {
            self.stop_server_confirmed = false;
        }

        // Return from expanded non-Browse section to Browse (or non-Folders section to Folders) on Esc
        if key == KeyEvent::Esc {
            if self.current_tab == TuiTab::Client && self.client_section != ClientSection::Browse {
                self.client_section = ClientSection::Browse;
                return;
            }
            if self.current_tab == TuiTab::Host
                && self.effective_host_section() != HostSection::Folders
            {
                self.set_host_section(HostSection::Folders);
                return;
            }
        }

        // Mouse click on collapsed accordion headers
        if let KeyEvent::MouseClick { col: _, row } = key {
            if self.current_tab == TuiTab::Client {
                if let Some((start, end)) = self.last_browse_header_range {
                    if row >= start && row <= end && self.client_section != ClientSection::Browse {
                        self.client_section = ClientSection::Browse;
                        return;
                    }
                } else if Some(row) == self.last_browse_header_y {
                    self.client_section = ClientSection::Browse;
                    return;
                }
                if let Some((start, end)) = self.last_downloads_header_range {
                    if row >= start && row <= end && self.client_section != ClientSection::Downloads
                    {
                        self.client_section = ClientSection::Downloads;
                        return;
                    }
                } else if Some(row) == self.last_downloads_header_y {
                    self.client_section = ClientSection::Downloads;
                    return;
                }
                if let Some((start, end)) = self.last_logs_header_range {
                    if row >= start && row <= end && self.client_section != ClientSection::Logs {
                        self.client_section = ClientSection::Logs;
                        return;
                    }
                } else if Some(row) == self.last_logs_header_y {
                    self.client_section = ClientSection::Logs;
                    return;
                }
            } else if self.current_tab == TuiTab::Host {
                let active_sec = self.effective_host_section();
                if let Some((start, end)) = self.last_host_logs_header_range {
                    if row >= start && row <= end && active_sec != HostSection::Logs {
                        self.set_host_section(HostSection::Logs);
                        return;
                    }
                }
                if let Some((start, end)) = self.last_host_uploads_header_range {
                    if row >= start && row <= end && active_sec != HostSection::Uploads {
                        self.set_host_section(HostSection::Uploads);
                        return;
                    }
                }
                if let Some((start, end)) = self.last_host_folders_header_range {
                    if row >= start && row <= end && active_sec != HostSection::Folders {
                        self.set_host_section(HostSection::Folders);
                        return;
                    }
                }
            }
        }

        // 3. Global shortcuts across both tabs
        match key {
            KeyEvent::Char('q') | KeyEvent::Esc => {
                let active_server_dl = self.active_server_downloads();
                let active_client_dl = self.has_active_client_downloads();
                let is_hosting = self.is_hosting_active();

                if (active_server_dl > 0 || active_client_dl || is_hosting) && !self.quit_confirmed
                {
                    self.quit_confirmed = true;
                    if active_server_dl > 0 && active_client_dl {
                        self.set_flash(format!(
                            "CRITICAL: Peer downloading from you ({}) & active downloads in progress! Press [q] again to exit.",
                            active_server_dl
                        ));
                    } else if active_server_dl > 0 {
                        self.set_flash(format!(
                            "CRITICAL: Peer downloading from your share ({} active transfer{})! Press [q] again to exit.",
                            active_server_dl,
                            if active_server_dl == 1 { "" } else { "s" }
                        ));
                    } else if active_client_dl && is_hosting {
                        self.set_flash("Warning: Folder sharing & downloads in progress! Press [q] again to stop sharing and exit.");
                    } else if active_client_dl {
                        self.set_flash("Warning: File downloads currently in progress from peers! Press [q] again to abort downloads and exit.");
                    } else {
                        self.set_flash("Warning: Share-Ring hosting is active! Press [q] again to stop sharing and exit.");
                    }
                    return;
                }

                self.should_quit = true;
                return;
            }
            KeyEvent::Char('?') | KeyEvent::F(1) => {
                self.show_how_it_works = true;
                return;
            }
            KeyEvent::Tab | KeyEvent::BackTab => {
                self.clear_errors();
                self.current_tab = match self.current_tab {
                    TuiTab::Client => TuiTab::Host,
                    TuiTab::Host => TuiTab::Client,
                };
                return;
            }
            KeyEvent::Char('1') => {
                self.clear_errors();
                self.current_tab = TuiTab::Client;
                return;
            }
            KeyEvent::Char('2') => {
                self.clear_errors();
                self.current_tab = TuiTab::Host;
                return;
            }
            KeyEvent::Char('v') => {
                self.show_secret_plain = !self.show_secret_plain;
                return;
            }
            KeyEvent::Char('e') => {
                let server_active = self
                    .server_handle
                    .as_ref()
                    .map(|h| h.is_running.load(std::sync::atomic::Ordering::Relaxed))
                    .unwrap_or(false);
                let client_downloading = self.has_active_client_downloads();
                if server_active && client_downloading {
                    self.set_flash("Stop hosting and wait for downloads to finish before changing the Share-Ring secret.");
                } else if server_active {
                    self.set_flash("Stop hosting first before changing the Share-Ring secret.");
                } else if client_downloading {
                    self.set_flash(
                        "Wait for downloads to finish before changing the Share-Ring secret.",
                    );
                } else {
                    self.active_prompt = Some(InputPrompt::new(
                        InputPromptKind::EditSecret,
                        "Edit Share-Ring Secret".to_string(),
                        format!("Enter shared LAN secret (min {} chars):", MIN_SECRET_LEN),
                        self.ring_secret.clone(),
                    ));
                }
                return;
            }
            KeyEvent::Char('r') => {
                let server_active = self
                    .server_handle
                    .as_ref()
                    .map(|h| h.is_running.load(std::sync::atomic::Ordering::Relaxed))
                    .unwrap_or(false);
                let client_downloading = self.has_active_client_downloads();
                if server_active && client_downloading {
                    self.set_flash("Stop hosting and wait for downloads to finish before randomizing the Share-Ring secret.");
                } else if server_active {
                    self.set_flash("Stop hosting first before randomizing the Share-Ring secret.");
                } else if client_downloading {
                    self.set_flash(
                        "Wait for downloads to finish before randomizing the Share-Ring secret.",
                    );
                } else {
                    self.ring_secret = generate_random_password();
                    self.set_flash("Generated new random Share-Ring secret.");
                }
                return;
            }
            KeyEvent::Char('y') => {
                let s = self.ring_secret.trim().to_string();
                self.copy_to_clipboard(&s, "Share-Ring Secret");
                return;
            }
            KeyEvent::Char('b') => {
                if self.current_tab == TuiTab::Client {
                    self.client_section = ClientSection::Browse;
                    return;
                }
            }
            KeyEvent::Char('f') => {
                if self.current_tab == TuiTab::Host {
                    self.set_host_section(HostSection::Folders);
                    return;
                }
            }
            KeyEvent::Char('u') => {
                if self.current_tab == TuiTab::Host {
                    if self.effective_host_section() == HostSection::Uploads {
                        self.set_host_section(HostSection::Folders);
                    } else {
                        self.set_host_section(HostSection::Uploads);
                    }
                    return;
                }
            }
            KeyEvent::Char('d') => {
                if self.current_tab == TuiTab::Client {
                    if self.client_section == ClientSection::Downloads {
                        self.client_section = ClientSection::Browse;
                    } else {
                        self.client_section = ClientSection::Downloads;
                    }
                    return;
                }
            }
            KeyEvent::Char('l') => {
                match self.current_tab {
                    TuiTab::Client => {
                        if self.client_section == ClientSection::Logs {
                            self.client_section = ClientSection::Browse;
                        } else {
                            self.client_section = ClientSection::Logs;
                        }
                        self.show_client_logs = self.client_section == ClientSection::Logs;
                    }
                    TuiTab::Host => {
                        if self.effective_host_section() == HostSection::Logs {
                            self.set_host_section(HostSection::Folders);
                        } else {
                            self.set_host_section(HostSection::Logs);
                        }
                    }
                }
                return;
            }
            _ => {}
        }

        // 4. Tab-specific shortcuts
        match self.current_tab {
            TuiTab::Client => self.handle_client_key(key),
            TuiTab::Host => self.handle_host_key(key),
        }
    }

    pub(super) fn handle_client_key(&mut self, key: KeyEvent) {
        match key {
            KeyEvent::Up | KeyEvent::ScrollUp | KeyEvent::Char('k') => match self.client_section {
                ClientSection::Browse => {
                    if self.selected_file_idx > 0 {
                        self.selected_file_idx -= 1;
                    }
                }
                ClientSection::Downloads => {
                    if self.selected_queue_idx > 0 {
                        self.selected_queue_idx -= 1;
                    }
                }
                ClientSection::Logs => {
                    if self.log_scroll_offset < self.client_logs.len() {
                        self.log_scroll_offset += 1;
                    }
                }
            },
            KeyEvent::Down | KeyEvent::ScrollDown | KeyEvent::Char('j') => {
                match self.client_section {
                    ClientSection::Browse => {
                        if self.selected_file_idx + 1 < self.client_file_list.len() {
                            self.selected_file_idx += 1;
                        }
                    }
                    ClientSection::Downloads => {
                        if self.selected_queue_idx + 1 < self.download_queue.len() {
                            self.selected_queue_idx += 1;
                        }
                    }
                    ClientSection::Logs => {
                        self.log_scroll_offset = self.log_scroll_offset.saturating_sub(1);
                    }
                }
            }
            KeyEvent::PageUp => match self.client_section {
                ClientSection::Browse => {
                    self.selected_file_idx = self.selected_file_idx.saturating_sub(10);
                }
                ClientSection::Downloads => {
                    self.selected_queue_idx = self.selected_queue_idx.saturating_sub(10);
                }
                ClientSection::Logs => {
                    self.log_scroll_offset =
                        (self.log_scroll_offset + 10).min(self.client_logs.len());
                }
            },
            KeyEvent::PageDown => match self.client_section {
                ClientSection::Browse => {
                    if !self.client_file_list.is_empty() {
                        self.selected_file_idx =
                            (self.selected_file_idx + 10).min(self.client_file_list.len() - 1);
                    }
                }
                ClientSection::Downloads => {
                    if !self.download_queue.is_empty() {
                        self.selected_queue_idx =
                            (self.selected_queue_idx + 10).min(self.download_queue.len() - 1);
                    }
                }
                ClientSection::Logs => {
                    self.log_scroll_offset = self.log_scroll_offset.saturating_sub(10);
                }
            },
            KeyEvent::Home => match self.client_section {
                ClientSection::Browse => self.selected_file_idx = 0,
                ClientSection::Downloads => self.selected_queue_idx = 0,
                ClientSection::Logs => self.log_scroll_offset = self.client_logs.len(),
            },
            KeyEvent::End => match self.client_section {
                ClientSection::Browse => {
                    if !self.client_file_list.is_empty() {
                        self.selected_file_idx = self.client_file_list.len() - 1;
                    }
                }
                ClientSection::Downloads => {
                    if !self.download_queue.is_empty() {
                        self.selected_queue_idx = self.download_queue.len() - 1;
                    }
                }
                ClientSection::Logs => self.log_scroll_offset = 0,
            },
            KeyEvent::Enter => {
                if self.client_section == ClientSection::Browse {
                    if let Some(entry) = self.client_file_list.get(self.selected_file_idx).cloned()
                    {
                        if entry.is_dir {
                            self.navigate_into(&entry.name);
                        }
                    }
                }
            }
            KeyEvent::Char(' ') | KeyEvent::Char('g') => {
                if self.client_section == ClientSection::Browse {
                    if let Some(entry) = self.client_file_list.get(self.selected_file_idx).cloned()
                    {
                        self.enqueue_download(entry);
                    }
                }
            }
            KeyEvent::Backspace | KeyEvent::Char('u') => {
                if self.client_section == ClientSection::Browse {
                    self.navigate_up();
                }
            }
            KeyEvent::F(5) => {
                if self.client_connected {
                    self.refresh_client_listing();
                } else {
                    self.trigger_lan_scan();
                }
            }
            KeyEvent::Char('s') => {
                self.trigger_lan_scan();
            }
            KeyEvent::Char('p') | KeyEvent::Right => {
                self.cycle_peer(true);
            }
            KeyEvent::Left => {
                self.cycle_peer(false);
            }
            KeyEvent::Char('i') => {
                self.active_prompt = Some(InputPrompt::new(
                    InputPromptKind::DirectIp,
                    "Direct IP Connect".to_string(),
                    "Enter LAN peer IP:".to_string(),
                    String::new(),
                ));
            }
            KeyEvent::Char('o') => {
                self.active_prompt = Some(InputPrompt::new(
                    InputPromptKind::DestFolder,
                    "Change Download Destination Folder".to_string(),
                    "Enter local directory path for downloads:".to_string(),
                    clean_display_path(&self.client_dest_folder),
                ));
            }
            KeyEvent::Char('D') => {
                if self.client_connected {
                    self.disconnect_client();
                }
            }
            KeyEvent::Char('c') => {
                if self.client_section == ClientSection::Logs {
                    self.client_logs.clear();
                    self.log_scroll_offset = 0;
                    self.set_flash("Cleared client activity log.");
                } else if self.active_queue_id.is_some() {
                    self.cancel_active_transfer();
                }
            }
            KeyEvent::Char('x') => {
                self.download_queue.retain(|i| {
                    matches!(
                        i.status,
                        QueueItemStatus::Pending | QueueItemStatus::Downloading
                    )
                });
                self.set_flash("Cleared finished queue items.");
            }
            KeyEvent::Delete => {
                if self.client_section == ClientSection::Downloads {
                    let mut visible_items: Vec<_> = self
                        .download_queue
                        .iter()
                        .filter(|i| !matches!(i.status, QueueItemStatus::Cancelled))
                        .map(|i| (i.id, i.status.clone(), i.entry.name.clone()))
                        .collect();
                    visible_items.sort_by_key(|(_, status, _)| queue_status_sort_rank(status));
                    if let Some((target_id, target_status, target_name)) =
                        visible_items.get(self.selected_queue_idx)
                    {
                        if *target_status == QueueItemStatus::Pending {
                            let tid = *target_id;
                            self.download_queue.retain(|i| i.id != tid);
                            self.total_eta_stabilizer.reset();
                            self.set_flash(format!("Removed '{}' from queue.", target_name));
                            if self.selected_queue_idx >= self.download_queue.len()
                                && !self.download_queue.is_empty()
                            {
                                self.selected_queue_idx = self.download_queue.len() - 1;
                            }
                        } else {
                            self.set_flash("Only pending items can be removed with Delete.");
                        }
                    }
                } else if let Some(pos) = self
                    .download_queue
                    .iter()
                    .rposition(|i| i.status == QueueItemStatus::Pending)
                {
                    if let Some(removed) = self.download_queue.remove(pos) {
                        self.total_eta_stabilizer.reset();
                        self.set_flash(format!("Removed '{}' from queue.", removed.entry.name));
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn effective_host_section(&self) -> HostSection {
        if self.show_server_logs {
            HostSection::Logs
        } else {
            self.host_section
        }
    }

    pub(super) fn set_host_section(&mut self, section: HostSection) {
        self.host_section = section;
        self.show_server_logs = section == HostSection::Logs;
    }

    pub(super) fn handle_host_key(&mut self, key: KeyEvent) {
        if key == KeyEvent::Char('S') {
            self.toggle_server();
            return;
        }
        if key == KeyEvent::Char('Y') {
            let ip = self
                .server_handle
                .as_ref()
                .map(|h| h.local_ip.clone())
                .unwrap_or_else(|| {
                    self.local_ips
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "127.0.0.1".to_string())
                });
            self.copy_to_clipboard(&ip, "Host IP");
            return;
        }

        let server_active = self
            .server_handle
            .as_ref()
            .map(|h| h.is_running.load(std::sync::atomic::Ordering::Relaxed))
            .unwrap_or(false);

        match self.effective_host_section() {
            HostSection::Logs => match key {
                KeyEvent::Up | KeyEvent::ScrollUp | KeyEvent::Char('k') => {
                    if self.server_log_scroll_offset < self.server_logs.len() {
                        self.server_log_scroll_offset += 1;
                    }
                    return;
                }
                KeyEvent::Down | KeyEvent::ScrollDown | KeyEvent::Char('j') => {
                    self.server_log_scroll_offset = self.server_log_scroll_offset.saturating_sub(1);
                    return;
                }
                KeyEvent::PageUp => {
                    self.server_log_scroll_offset =
                        (self.server_log_scroll_offset + 10).min(self.server_logs.len());
                    return;
                }
                KeyEvent::PageDown => {
                    self.server_log_scroll_offset =
                        self.server_log_scroll_offset.saturating_sub(10);
                    return;
                }
                KeyEvent::Home => {
                    self.server_log_scroll_offset = self.server_logs.len();
                    return;
                }
                KeyEvent::End => {
                    self.server_log_scroll_offset = 0;
                    return;
                }
                KeyEvent::Char('c') => {
                    self.server_logs.clear();
                    self.server_log_scroll_offset = 0;
                    self.set_flash("Cleared server activity log.");
                    return;
                }
                KeyEvent::Char('b') | KeyEvent::Char('f') => {
                    self.set_host_section(HostSection::Folders);
                    return;
                }
                _ => return,
            },
            HostSection::Uploads => {
                let upload_count = self
                    .server_handle
                    .as_ref()
                    .map(|h| h.active_uploads_snapshot().len())
                    .unwrap_or(0);
                match key {
                    KeyEvent::Up | KeyEvent::ScrollUp | KeyEvent::Char('k') => {
                        self.upload_scroll_offset = self.upload_scroll_offset.saturating_sub(1);
                        return;
                    }
                    KeyEvent::Down | KeyEvent::ScrollDown | KeyEvent::Char('j') => {
                        if self.upload_scroll_offset + 1 < upload_count {
                            self.upload_scroll_offset += 1;
                        }
                        return;
                    }
                    KeyEvent::PageUp | KeyEvent::Home => {
                        self.upload_scroll_offset = 0;
                        return;
                    }
                    KeyEvent::PageDown | KeyEvent::End => {
                        self.upload_scroll_offset = upload_count.saturating_sub(1);
                        return;
                    }
                    KeyEvent::Char('b') | KeyEvent::Char('f') => {
                        self.set_host_section(HostSection::Folders);
                        return;
                    }
                    _ => return,
                }
            }
            HostSection::Folders => {}
        }

        match key {
            KeyEvent::Up | KeyEvent::Char('k') => {
                if self.selected_host_folder_idx > 0 {
                    self.selected_host_folder_idx -= 1;
                }
            }
            KeyEvent::Down | KeyEvent::Char('j') => {
                if self.selected_host_folder_idx + 1 < self.host_folders.len() {
                    self.selected_host_folder_idx += 1;
                }
            }
            KeyEvent::Char('a') => {
                self.active_prompt = Some(InputPrompt::new(
                    InputPromptKind::AddHostFolder,
                    "Add Folder to Share (Read-Only)".to_string(),
                    "Enter local folder path to share into the ring:".to_string(),
                    String::new(),
                ));
            }
            KeyEvent::Char('F') => {
                self.active_prompt = Some(InputPrompt::new(
                    InputPromptKind::AddHostFile,
                    "Add File to Share (Read-Only)".to_string(),
                    "Enter local file path to share into the ring:".to_string(),
                    String::new(),
                ));
            }
            KeyEvent::Delete | KeyEvent::Char('d') => {
                self.clear_errors();
                if self.selected_host_folder_idx < self.host_folders.len() {
                    let target_folder = &self.host_folders[self.selected_host_folder_idx];
                    let is_last = self.host_folders.len() <= 1;
                    let folder_dl = self
                        .server_handle
                        .as_ref()
                        .map(|h| h.active_downloads_for_folder(target_folder))
                        .unwrap_or(0);
                    let active_dl = if is_last {
                        self.active_server_downloads().max(folder_dl)
                    } else {
                        folder_dl
                    };

                    if server_active && active_dl > 0 && !self.stop_server_confirmed {
                        self.stop_server_confirmed = true;
                        let action = if is_last {
                            "remove last share and stop sharing"
                        } else {
                            "abort transfer and remove share"
                        };
                        self.set_flash(format!(
                            "CRITICAL: Peer is downloading ({} active transfer{})! Press [Delete/d] again to {}.",
                            active_dl,
                            if active_dl == 1 { "" } else { "s" },
                            action
                        ));
                    } else if is_last && server_active {
                        self.stop_server_confirmed = false;
                        let removed = self.host_folders.remove(self.selected_host_folder_idx);
                        self.host_share_sizes.invalidate(&removed);
                        self.selected_host_folder_idx = 0;
                        self.toggle_server();
                        self.set_flash(format!(
                            "Removed last share '{}' and stopped sharing.",
                            clean_display_path(&removed)
                        ));
                    } else {
                        self.stop_server_confirmed = false;
                        let removed = self.host_folders.remove(self.selected_host_folder_idx);
                        self.host_share_sizes.invalidate(&removed);
                        if self.selected_host_folder_idx >= self.host_folders.len() {
                            self.selected_host_folder_idx =
                                self.host_folders.len().saturating_sub(1);
                        }
                        if let Some(ref handle) = self.server_handle {
                            let _ = handle.update_shared_folders(self.host_folders.clone());
                        }
                        self.set_flash(format!("Removed share '{}'", clean_display_path(&removed)));
                    }
                }
            }
            KeyEvent::Char('C') if !server_active => {
                self.clear_errors();
                self.host_folders.clear();
                self.host_share_sizes.clear();
                self.selected_host_folder_idx = 0;
                self.set_flash("Cleared shared items list.");
            }
            _ => {}
        }
    }
}
