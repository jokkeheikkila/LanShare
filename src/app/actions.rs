use super::*;

impl LanShareApp {
    pub(super) fn trigger_ring_scan(&mut self) {
        self.clear_errors();
        let secret = self.ring_secret.trim().to_string();
        if secret.len() < MIN_SECRET_LEN {
            return;
        }
        self.is_scanning = true;

        let (scan_tx, scan_rx) = channel();
        self.scan_rx = Some(scan_rx);
        let is_test = self.test_mode;

        self.tokio_rt.spawn(async move {
            let dur = Duration::from_millis(if is_test { 600 } else { 1500 });
            let mut peers = client::scan_lan_for_hosts(dur, Some(&secret)).await;
            if is_test {
                for mock_peer in default_mock_peers() {
                    if !peers.iter().any(|p| p.ip == mock_peer.ip) {
                        peers.push(mock_peer);
                    }
                }
            }
            sort_peers_alphabetically(&mut peers);
            let _ = scan_tx.send(peers);
        });
    }

    pub(super) fn host_unavailable_message(&self) -> String {
        let host = if self.selected_peer_name.trim().is_empty() {
            if self.client_ip.trim().is_empty() {
                "Host".to_string()
            } else {
                self.client_ip.clone()
            }
        } else {
            self.selected_peer_name.clone()
        };
        format!("Host '{}' is no longer available (connection lost).", host)
    }

    pub(super) fn mark_client_connection_lost(&mut self) {
        self.client_connection_lost = true;
        self.client_stream = None;
        let msg = self.host_unavailable_message();
        self.client_error = Some(msg.clone());
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.push_client_log(format!("[{}] {}", ts, msg));
    }

    pub(super) fn disconnect_client_session(&mut self) {
        self.client_connected = false;
        self.client_connection_lost = false;
        self.connected_via_direct_ip = false;
        self.mock_session = false;
        self.client_ip.clear();
        self.selected_peer_name.clear();
        self.client_handshake = None;
        self.client_stream = None;
        self.client_current_path.clear();
        self.client_file_list.clear();
        self.set_client_loading(false);
        self.discovered_peers = if self.test_mode {
            default_mock_peers()
        } else {
            Vec::new()
        };
    }

    pub(super) fn set_client_loading(&mut self, loading: bool) {
        if loading {
            self.client_loading = true;
            self.client_loading_started_at
                .get_or_insert_with(Instant::now);
        } else {
            self.client_loading = false;
            self.client_loading_started_at = None;
        }
    }

    pub(super) fn select_and_connect_peer(&mut self, peer: &DiscoveredPeer) {
        self.clear_errors();
        self.connected_via_direct_ip = false;
        self.client_ip = peer.ip.clone();
        self.client_port = peer.port;
        self.selected_peer_name = peer.host_name.clone();
        if peer.ip.starts_with("mock://") {
            self.connect_mock_session(&peer.host_name, &peer.ip);
        } else {
            self.trigger_connect();
        }
    }

    pub(super) fn connect_mock_session(&mut self, host_label: &str, mock_ip: &str) {
        if let Some(mut old_stream) = self.client_stream.take() {
            self.tokio_rt.spawn(async move {
                let _ = old_stream.shutdown().await;
            });
        }
        self.client_connected = true;
        self.client_connection_lost = false;
        self.set_client_loading(false);
        self.connected_via_direct_ip = false;
        self.mock_session = true;
        self.client_ip = mock_ip.to_string();
        self.selected_peer_name = host_label.to_string();
        self.client_current_path.clear();
        self.hovered_browse_download_idx = None;
        self.client_handshake = Some(HandshakeResponse {
            authenticated: true,
            server_name: host_label.to_string(),
            message: "Connected to simulated LAN host.".to_string(),
            server_auth_token: Vec::new(),
        });
        self.client_file_list = mock_directory_entries(mock_ip, "");
        self.client_error = None;
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.push_client_log(format!(
            "[{}] Connected to simulated LAN host '{}'.",
            ts, host_label
        ));
    }

    pub(super) fn trigger_connect(&mut self) {
        self.clear_errors();
        let ip = self.client_ip.trim().to_string();
        if self.test_mode
            && (ip.starts_with("mock://") || (ip.is_empty() && self.server_handle.is_none()))
        {
            let (label, target_ip) = if ip.contains("alice") {
                ("Alice-Laptop (Test Mode)", "mock://alice-laptop")
            } else {
                ("Mock-Gaming-PC (Test Mode)", "mock://gaming-pc")
            };
            self.connect_mock_session(label, target_ip);
            return;
        }

        if let Some(mut old_stream) = self.client_stream.take() {
            self.tokio_rt.spawn(async move {
                let _ = old_stream.shutdown().await;
            });
        }
        self.client_connected = false;
        self.client_connection_lost = false;
        self.mock_session = false;
        self.client_handshake = None;
        self.client_current_path.clear();
        self.client_file_list.clear();
        self.hovered_browse_download_idx = None;

        let pwd = self.ring_secret.trim().to_string();
        let port = self.client_port;
        let tx = self.client_action_tx.clone();
        self.set_client_loading(true);

        self.tokio_rt.spawn(async move {
            match client::connect_to_host(&ip, port, &pwd).await {
                Ok((stream, resp)) => {
                    let _ = tx.send(ClientActionResult::Connected(stream, resp, ip, port));
                }
                Err(e) => {
                    let _ = tx.send(ClientActionResult::ConnectFailed(e));
                }
            }
        });
    }

    pub(super) fn request_listing_for_path(&mut self, target_path: String) {
        self.clear_errors();
        if self.mock_session {
            self.client_current_path = target_path;
            self.client_file_list =
                mock_directory_entries(&self.client_ip, &self.client_current_path);
            self.hovered_browse_download_idx = None;
            self.client_error = None;
            return;
        }

        if self.client_connection_lost {
            self.client_error = Some(self.host_unavailable_message());
            return;
        }

        if self.client_loading {
            return;
        }

        if let Some(mut stream) = self.client_stream.take() {
            let tx = self.client_action_tx.clone();
            self.client_current_path = target_path.clone();
            self.client_file_list.clear();
            self.hovered_browse_download_idx = None;
            self.set_client_loading(true);

            self.tokio_rt.spawn(async move {
                match client::request_directory_listing_with_notice_checked(
                    &mut stream,
                    &target_path,
                )
                .await
                {
                    Ok((entries, notice)) => {
                        let _ = tx.send(ClientActionResult::ListingLoaded(
                            stream,
                            target_path,
                            entries,
                            notice,
                        ));
                    }
                    Err(e) => {
                        if e.connection_lost {
                            let _ = stream.shutdown().await;
                            let _ = tx.send(ClientActionResult::ListingFailed(None, e.message));
                        } else {
                            let _ =
                                tx.send(ClientActionResult::ListingFailed(Some(stream), e.message));
                        }
                    }
                }
            });
        } else if self.client_connected {
            self.mark_client_connection_lost();
        }
    }

    pub(super) fn refresh_client_listing(&mut self) {
        self.request_listing_for_path(self.client_current_path.clone());
    }

    pub(super) fn navigate_into(&mut self, folder_name: &str) {
        let target_path = if self.client_current_path.is_empty() {
            folder_name.to_string()
        } else {
            format!("{}/{}", self.client_current_path, folder_name)
        };
        self.request_listing_for_path(target_path);
    }

    pub(super) fn navigate_up(&mut self) {
        if self.client_current_path.is_empty() {
            if self.client_connection_lost {
                self.client_error = Some(self.host_unavailable_message());
            } else {
                self.clear_errors();
            }
            return;
        }
        let target_path = if let Some(idx) = self.client_current_path.rfind('/') {
            self.client_current_path[..idx].to_string()
        } else {
            String::new()
        };
        self.request_listing_for_path(target_path);
    }

    pub(super) fn cancel_active_transfer(&mut self) {
        self.clear_errors();
        if let Some(tx) = self.transfer_cancel_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(active_id) = self.active_queue_id.take() {
            self.download_queue.retain(|i| i.id != active_id);
        }
        self.active_progress = None;
        self.active_eta_stabilizer.reset();
        self.total_eta_stabilizer.reset();
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.push_client_log(format!("[{}] Transfer cancelled by user.", ts));
    }

    pub(super) fn cancel_all_downloads(&mut self) {
        self.cancel_active_transfer();
        self.download_queue.retain(|i| {
            !matches!(
                i.status,
                QueueItemStatus::Downloading
                    | QueueItemStatus::Pending
                    | QueueItemStatus::Cancelled
            )
        });
    }

    pub(super) fn enqueue_download(&mut self, entry: FileEntry) {
        self.clear_errors();
        if !self.mock_session
            && (self.client_connection_lost
                || (self.client_connected && !self.client_loading && self.client_stream.is_none()))
        {
            self.mark_client_connection_lost();
            return;
        }
        let remote_subpath = if self.client_current_path.is_empty() {
            entry.name.clone()
        } else {
            format!("{}/{}", self.client_current_path, entry.name)
        };

        if self.download_queue.iter().any(|i| {
            i.conn_ctx.ip == self.client_ip
                && i.remote_subpath == remote_subpath
                && matches!(
                    i.status,
                    QueueItemStatus::Pending | QueueItemStatus::Downloading
                )
        }) {
            self.clipboard_flash = Some((
                format!("'{}' is already in the download queue.", entry.name),
                Instant::now(),
            ));
            return;
        }

        let id = self.next_queue_id;
        self.next_queue_id += 1;

        let peer_name = self
            .client_handshake
            .as_ref()
            .map(|h| h.server_name.clone())
            .unwrap_or_else(|| self.client_ip.clone());

        let total_bytes = if entry.is_dir {
            if self.mock_session {
                Some(mock_folder_total_bytes(&self.client_ip, &remote_subpath))
            } else {
                None
            }
        } else {
            Some(entry.size)
        };

        let conn_ctx = ConnectionContext {
            ip: self.client_ip.clone(),
            port: self.client_port,
            password: self.ring_secret.trim().to_string(),
            peer_name: Some(peer_name.clone()),
        };

        let item = QueuedDownloadItem {
            id,
            peer_name: peer_name.clone(),
            conn_ctx: conn_ctx.clone(),
            is_mock: self.mock_session,
            entry: entry.clone(),
            remote_subpath: remote_subpath.clone(),
            local_dest_dir: self.client_dest_folder.clone(),
            status: QueueItemStatus::Pending,
            started_at: None,
            elapsed_duration: None,
            completed_at: None,
            total_bytes,
        };

        self.download_queue.push_back(item);
        self.total_eta_stabilizer.reset();
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let kind = if entry.is_dir { "folder" } else { "file" };
        self.push_client_log(format!(
            "[{}] Queued {} '{}' from {}.",
            ts, kind, entry.name, peer_name
        ));

        if self.active_queue_id.is_none() {
            self.start_next_queued_download();
        } else if entry.is_dir && total_bytes.is_none() && !self.mock_session {
            let tx = self.client_action_tx.clone();
            self.tokio_rt.spawn(async move {
                if let Some(bytes) =
                    resolve_remote_folder_total_bytes(conn_ctx, remote_subpath).await
                {
                    let _ = tx.send(ClientActionResult::FolderSizeResolved {
                        id,
                        total_bytes: bytes,
                    });
                }
            });
        }
    }

    pub(super) fn start_next_queued_download(&mut self) {
        spawn_next_queued_download(
            &self.tokio_rt,
            &mut self.download_queue,
            &mut self.active_queue_id,
            &mut self.transfer_cancel_tx,
            &self.client_action_tx,
            &self.progress_tx,
        );
    }
}
